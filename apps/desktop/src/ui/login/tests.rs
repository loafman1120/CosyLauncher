use super::{Account, Action, Arc, CancellationToken, Error, Login};

#[test]
fn minecraft_denials_identify_the_failed_request_and_allow_retry() {
    use super::AuthStage;
    let mut login = Login {
        online: true,
        ..Default::default()
    };
    for (stage, label) in [
        (AuthStage::MinecraftLogin, super::M::DeniedLogin),
        (AuthStage::Store, super::M::DeniedStore),
        (AuthStage::Profile, super::M::DeniedProfile),
        (AuthStage::License, super::M::DeniedLicense),
    ] {
        login.failed(Action::Online, Error::AuthForbidden(stage));
        assert_eq!(login.error, Some(label));
        assert!(matches!(login.retry, Some(Action::Online)));
        assert!(!login.ready());
    }
}

#[test]
fn microsoft_success_closes_dialog_before_minecraft_is_ready() {
    let mut login = Login {
        online: true,
        adding: true,
        action: Some(Action::Authorize),
        pending: Some(CancellationToken::new()),
        verification: Some(super::Verification {
            code: "test".into(),
            uri: String::new(),
        }),
        ..Default::default()
    };
    login.authorized();
    assert!(login.verification.is_none());
    assert!(login.authorized_device);
    assert!(!login.ready());
    assert!(login.selected("Steve").is_none());
    login.cancel();
    assert!(!login.authorized_device);
    assert!(login.pending.is_none());
}

#[test]
fn pending_login_never_uses_offline_identity() {
    let token = CancellationToken::new();
    let mut login = Login {
        online: true,
        pending: Some(token.clone()),
        ..Default::default()
    };
    assert!(login.selected("Steve").is_none());
    login.cancel();
    assert!(token.is_cancelled());
    assert!(!login.ready());
}

#[test]
fn renewal_blocks_launch_and_only_revocation_requires_a_browser() {
    let mut login = Login {
        online: true,
        pending: Some(CancellationToken::new()),
        account: Some(Arc::new(Account::offline("Alex").unwrap())),
        ..Default::default()
    };
    assert!(!login.ready());
    assert!(login.selected("Steve").is_none());
    login.cancel();
    login.failed(Action::Renew, Error::Credential);
    assert!(matches!(login.retry, Some(Action::Online)));
    assert!(!login.ready());
    login.failed(Action::Startup, Error::Auth("deletion pending"));
    assert!(matches!(login.retry, Some(Action::Forget)));
}

#[test]
fn choosing_a_saved_profile_waits_for_explicit_sign_in() {
    let account = Arc::new(Account::offline("Alex").unwrap());
    let id = account.id;
    let mut login = Login {
        online: true,
        menu: true,
        account: Some(account),
        ..Default::default()
    };
    login.pick(Some(id));
    assert!(!login.menu && login.pending.is_none());
    assert!(login.selected("Steve").is_none());
    assert!(matches!(login.picker_action(), Action::Select(chosen) if chosen == id));
    login.pick(None);
    assert!(matches!(login.picker_action(), Action::Authorize));
}

#[test]
fn switching_opens_the_closed_picker_without_discarding_the_account() {
    let mut login = Login {
        online: true,
        account: Some(Arc::new(Account::offline("Alex").unwrap())),
        ..Default::default()
    };
    login.show_picker();
    assert!(login.adding && !login.menu);
    assert!(login.selected("Steve").is_none());
    assert_eq!(login.account.as_ref().unwrap().name, "Alex");
}

#[test]
fn switching_modes_preserves_the_selected_session() {
    let mut login = Login {
        account: Some(Arc::new(Account::offline("Alex").unwrap())),
        ..Default::default()
    };
    assert_eq!(login.selected("Steve").unwrap().name, "Steve");
    login.online = true;
    assert_eq!(login.selected("Steve").unwrap().name, "Alex");
    login.failed(Action::Renew, Error::Auth("refresh revoked"));
    assert!(matches!(login.retry, Some(Action::Authorize)));
    assert!(login.selected("Steve").is_none());
}
