//! Session refresh and Android mobile cookie staging/verification against
//! YouTube Music `account_menu`, guarded by monotonic session epochs.

use std::sync::atomic::Ordering;
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use std::time::Duration;

#[cfg(any(target_os = "android", test))]
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::account::{account_identity, apply_channel_metadata, classify_plan};
#[cfg(not(target_os = "android"))]
use super::cookies::{google_cookies, is_for_music, netscape, Cookie};
#[cfg(any(target_os = "android", test))]
use super::cookies::{mobile_cookie_identity, sapisid_from_header, valid_mobile_cookie_header};
#[cfg(not(target_os = "android"))]
use super::LOGIN_LABEL;
#[cfg(any(target_os = "android", test))]
use super::{AuthInfo, MOBILE_COOKIE_SCOPE_VERSION};
use super::{Auth, Plan, SavedIdentity, Session};
use crate::ytm::Ytm;

#[cfg(any(target_os = "android", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MobileCookieOutcome {
    StaleEpoch,
    Verified {
        switched: bool,
        purge_offline: bool,
        halt_playback: bool,
    },
}

impl Auth {
    #[cfg(any(target_os = "android", test))]
    pub(super) async fn verify_and_apply_mobile_cookies<F, Fut>(
        &self,
        cookie_header: String,
        authuser: Option<String>,
        page_id: Option<String>,
        cookie_scope_version: Option<u32>,
        refresh_only: bool,
        fetch_menu: F,
    ) -> Result<(AuthInfo, MobileCookieOutcome), String>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Value, String>>,
    {
        if cookie_scope_version != Some(MOBILE_COOKIE_SCOPE_VERSION) {
            return Err("unscoped mobile cookies".into());
        }
        if !valid_mobile_cookie_header(&cookie_header) {
            return Err("invalid mobile cookie header".into());
        }
        let sapisid = sapisid_from_header(&cookie_header)
            .ok_or_else(|| "missing SAPISID cookie".to_owned())?;
        let start_epoch = self.session_epoch.load(Ordering::SeqCst);
        let _guard = self.refresh_lock.lock().await;
        if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
            return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
        }
        let before = self.session();
        if refresh_only && !self.identity_file.is_file() {
            return Err("cookie refresh unavailable".into());
        }
        let (user_idx, pid) = mobile_cookie_identity(&before, refresh_only, authuser, page_id);

        // Stage candidate cookies in memory ONLY (`None` leaves identity.json untouched)
        // so `ytm.account_menu()` authenticates using the candidate cookies without committing
        // or running destructive switch side effects before verification succeeds.
        let staged_session = Session {
            signed_in: true,
            plan: Plan::Unknown,
            name: String::new(),
            avatar: None,
            channel_id: None,
            cookie_header: cookie_header.clone(),
            sapisid: sapisid.clone(),
            authuser: user_idx.clone(),
            page_id: pid.clone(),
            cookie_scope_version: MOBILE_COOKIE_SCOPE_VERSION,
            identity_switched_pending: false,
        };
        if !self.commit_session_if_epoch(start_epoch, staged_session, None) {
            return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
        }

        let menu_result = fetch_menu().await;
        if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
            return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
        }

        match menu_result {
            Ok(menu) => {
                let (name, avatar) = account_identity(&menu);
                if name.trim().is_empty() {
                    if refresh_only {
                        self.sign_out_locally_if_epoch(start_epoch);
                    } else {
                        let _ = self.commit_session_if_epoch(start_epoch, before, None);
                    }
                    return Err("mobile_auth_unverified".into());
                }

                let (plan, links) = classify_plan(&menu);
                let profile_identity = (user_idx.clone(), pid.clone(), sapisid.clone());
                let mut verified_session = Session {
                    signed_in: true,
                    plan,
                    name: name.clone(),
                    avatar,
                    channel_id: None,
                    cookie_header: cookie_header.clone(),
                    sapisid: sapisid.clone(),
                    authuser: user_idx.clone(),
                    page_id: pid.clone(),
                    cookie_scope_version: MOBILE_COOKIE_SCOPE_VERSION,
                    identity_switched_pending: false,
                };
                apply_channel_metadata(&mut verified_session, &menu, &profile_identity);

                let identity_switched = before.signed_in
                    && (before.identity_switched_pending
                        || before.authuser != user_idx
                        || before.page_id != pid
                        || (!before.name.is_empty() && before.name != verified_session.name)
                        || (before.channel_id.is_some()
                            && verified_session.channel_id.is_some()
                            && before.channel_id != verified_session.channel_id));
                let switched = identity_switched
                    || (before.signed_in && before.sapisid != sapisid);
                let purge_offline = switched || (before.signed_in && plan == Plan::Free);
                let halt_playback = purge_offline;

                let saved = SavedIdentity {
                    authuser: user_idx,
                    page_id: pid,
                    cookie_header: Some(cookie_header),
                    sapisid: Some(sapisid),
                    cookie_scope_version: MOBILE_COOKIE_SCOPE_VERSION,
                    name: Some(name),
                };
                if !self.commit_session_if_epoch(start_epoch, verified_session, Some(&saved)) {
                    return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
                }
                let Some(info) = self.info_if_epoch(start_epoch) else {
                    return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
                };
                log::info!(
                    "mobile signed in; plan {plan:?}; authuser: {}; premium-related links: {links:?}",
                    info.name
                );
                Ok((
                    info,
                    MobileCookieOutcome::Verified {
                        switched,
                        purge_offline,
                        halt_playback,
                    },
                ))
            }
            Err(err) => {
                if refresh_only {
                    let same_verified_identity = before.signed_in
                        && before.cookie_scope_version == MOBILE_COOKIE_SCOPE_VERSION
                        && !before.name.trim().is_empty()
                        && before.sapisid == sapisid
                        && before.authuser == user_idx
                        && before.page_id == pid;
                    if err != "auth_required" && same_verified_identity {
                        let mut graced = before.clone();
                        graced.cookie_header = cookie_header;
                        if !self.commit_session_if_epoch(start_epoch, graced, None) {
                            return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
                        }
                        let Some(info) = self.info_if_epoch(start_epoch) else {
                            return Ok((self.info(), MobileCookieOutcome::StaleEpoch));
                        };
                        return Ok((
                            info,
                            MobileCookieOutcome::Verified {
                                switched: false,
                                purge_offline: false,
                                halt_playback: false,
                            },
                        ));
                    }
                    if err == "auth_required" {
                        self.sign_out_locally_if_epoch(start_epoch);
                    } else {
                        let _ = self.commit_session_if_epoch(start_epoch, before, None);
                    }
                    return Err("mobile_auth_unverified".into());
                }
                let _ = self.commit_session_if_epoch(start_epoch, before, None);
                Err("mobile_auth_unverified".into())
            }
        }
    }

    pub(super) async fn refresh(&self, app: &AppHandle, ytm: &Ytm) {
        let start_epoch = self.session_epoch.load(Ordering::SeqCst);
        let _guard = self.refresh_lock.lock().await;
        self.refresh_with_epoch(app, ytm, start_epoch).await;
    }

    async fn refresh_with_epoch(&self, app: &AppHandle, ytm: &Ytm, start_epoch: u64) {
        if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
            return;
        }
        let before = self.session();
        #[cfg(not(target_os = "android"))]
        let (sapisid, header) = {
            let window = app
                .get_webview_window("main")
                .or_else(|| app.get_webview_window(LOGIN_LABEL));
            let Some(window) = window else { return };
            let mut cookies = google_cookies(&window);
            let get = |c_list: &[Cookie], name: &str| {
                c_list
                    .iter()
                    .find(|c| c.name() == name)
                    .map(|c| c.value().to_owned())
            };
            let mut sapisid =
                get(&cookies, "SAPISID").or_else(|| get(&cookies, "__Secure-3PAPISID"));

            if sapisid.is_none() && before.signed_in {
                for wait_ms in [120, 250, 500] {
                    tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                    if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
                        return;
                    }
                    cookies = google_cookies(&window);
                    sapisid =
                        get(&cookies, "SAPISID").or_else(|| get(&cookies, "__Secure-3PAPISID"));
                    if sapisid.is_some() {
                        break;
                    }
                }
            }

            if sapisid.is_none() {
                if let Some(login) = app.get_webview_window(LOGIN_LABEL) {
                    let login_cookies = google_cookies(&login);
                    if get(&login_cookies, "SAPISID").is_some()
                        || get(&login_cookies, "__Secure-3PAPISID").is_some()
                    {
                        cookies = login_cookies;
                        sapisid =
                            get(&cookies, "SAPISID").or_else(|| get(&cookies, "__Secure-3PAPISID"));
                    }
                }
            }

            if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
                return;
            }

            match sapisid {
                Some(sap) => {
                    let h = cookies
                        .iter()
                        .filter(|c| is_for_music(c))
                        .map(|c| format!("{}={}", c.name(), c.value()))
                        .collect::<Vec<_>>()
                        .join("; ");
                    match self.write_cookie_if_epoch(start_epoch, netscape(&cookies).as_bytes()) {
                        Ok(true) => {}
                        Ok(false) => return,
                        Err(e) => log::warn!("cookie file could not be written: {e}"),
                    }
                    (sap, h)
                }
                None if before.signed_in
                    && !before.sapisid.is_empty()
                    && !before.cookie_header.is_empty() =>
                {
                    (before.sapisid.clone(), before.cookie_header.clone())
                }
                None => {
                    if before.signed_in {
                        log::warn!("cookies temporarily unreadable; keeping session intact");
                        return;
                    }
                    ytm.clear_page_cache();
                    self.sign_out_locally_if_epoch(start_epoch);
                    return;
                }
            }
        };
        #[cfg(target_os = "android")]
        let (sapisid, header) = {
            if before.signed_in
                && before.cookie_scope_version == MOBILE_COOKIE_SCOPE_VERSION
                && !before.sapisid.is_empty()
                && !before.cookie_header.is_empty()
            {
                (before.sapisid.clone(), before.cookie_header.clone())
            } else {
                ytm.clear_page_cache();
                return;
            }
        };
        if self.session_epoch.load(Ordering::SeqCst) != start_epoch {
            return;
        }
        let current_authuser = self.authuser();
        let current_page_id = self.page_id();
        let account_switched = before.identity_switched_pending
            || (before.signed_in
                && (before.authuser != current_authuser
                    || before.page_id != current_page_id
                    || before.sapisid != sapisid));
        if account_switched {
            crate::player::halt(app);
            if let Some(resolver) = app.try_state::<Arc<crate::resolve::Resolver>>() {
                resolver.clear();
            }
            if let Some(native) = app.try_state::<Arc<crate::native::Native>>() {
                native.reset();
            }
            if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
                offline.purge_all(Some(app));
            }
        }
        let saved = SavedIdentity {
            authuser: current_authuser.clone(),
            page_id: current_page_id.clone(),
            cookie_header: Some(header.clone()),
            sapisid: Some(sapisid.clone()),
            cookie_scope_version: before.cookie_scope_version,
            name: (!before.name.trim().is_empty() && !account_switched)
                .then(|| before.name.clone()),
        };
        let profile_identity = (
            current_authuser.clone(),
            current_page_id.clone(),
            sapisid.clone(),
        );
        let next_session = Session {
            signed_in: true,
            plan: if account_switched {
                Plan::Unknown
            } else {
                before.plan
            },
            name: if account_switched {
                String::new()
            } else {
                before.name.clone()
            },
            avatar: if account_switched {
                None
            } else {
                before.avatar.clone()
            },
            channel_id: if account_switched {
                None
            } else {
                before.channel_id.clone()
            },
            cookie_header: header,
            sapisid,
            authuser: current_authuser.clone(),
            page_id: current_page_id.clone(),
            cookie_scope_version: before.cookie_scope_version,
            identity_switched_pending: false,
        };
        if !self.commit_session_if_epoch(start_epoch, next_session, Some(&saved)) {
            return;
        }
        if let Some(ytm_state) = app.try_state::<Ytm>() {
            ytm_state.clear_page_cache();
        } else {
            ytm.clear_page_cache();
        }

        match ytm.account_menu().await {
            Ok(menu) => {
                let (name, avatar) = account_identity(&menu);
                let (plan, links) = classify_plan(&menu);
                log::info!(
                    "signed in; plan {plan:?}; authuser: {current_authuser}; premium-related links: {links:?}"
                );
                let other_person = before.identity_switched_pending
                    || (!before.name.is_empty() && !name.is_empty() && before.name != name)
                    || (before.signed_in
                        && (before.authuser != current_authuser
                            || before.page_id != current_page_id));
                if !self.update_session_if_epoch(start_epoch, |s| {
                    s.name = name;
                    s.avatar = avatar;
                    s.plan = plan;
                    apply_channel_metadata(s, &menu, &profile_identity);
                }) {
                    return;
                }
                if other_person || account_switched {
                    if let Some(ytm_state) = app.try_state::<Ytm>() {
                        ytm_state.clear_page_cache();
                    } else {
                        ytm.clear_page_cache();
                    }
                }
                if before.signed_in
                    && !account_switched
                    && (other_person || self.check_playback().is_err())
                {
                    crate::player::halt(app);
                    if let Some(resolver) = app.try_state::<Arc<crate::resolve::Resolver>>() {
                        resolver.clear();
                    }
                    if let Some(native) = app.try_state::<Arc<crate::native::Native>>() {
                        native.reset();
                    }
                    if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
                        offline.purge_all(Some(app));
                    }
                } else if before.signed_in && account_switched && self.check_playback().is_err() {
                    crate::player::halt(app);
                }
            }
            Err(e) => {
                log::warn!("account menu unavailable ({e}); plan unknown; preserving session");
                let saved_name = before.name;
                let saved_avatar = before.avatar;
                let _ = self.update_session_if_epoch(start_epoch, |s| {
                    if s.name.is_empty() && !saved_name.is_empty() && !account_switched {
                        s.name = saved_name;
                        s.avatar = saved_avatar;
                    }
                });
            }
        }
    }
}
