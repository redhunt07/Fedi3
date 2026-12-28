use fedi3_core::{
    runtime::{self, CoreStartConfig},
    social_db::SocialDb,
};
fn port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn config(base: &std::path::Path, domain: &str) -> CoreStartConfig {
    CoreStartConfig {
        username: "alice".into(),
        domain: domain.into(),
        public_base_url: format!("https://{domain}"),
        relay_ws: String::new(),
        relay_token: None,
        bind: format!("127.0.0.1:{}", port()),
        data_dir_base: Some(base.display().to_string()),
        ..Default::default()
    }
}
#[test]
fn equal_usernames_on_different_relays_do_not_share_storage_and_legacy_data_survives() {
    let root = fedi3_core::test_support::TempDir::new("account-scoped-storage");
    let legacy = root.path().join("alice");
    std::fs::create_dir_all(&legacy).unwrap();
    let db = SocialDb::open(legacy.join("fedi3.db")).unwrap();
    db.set_local_meta("public_base_url", "https://one.example")
        .unwrap();
    db.add_follower("https://friend.example/actor").unwrap();
    let original = fedi3_core::keys::load_or_generate_identity(&legacy).unwrap();
    let cfg = config(root.path(), "one.example");
    let handle = runtime::start(cfg.clone()).unwrap();
    runtime::stop(handle).unwrap();
    assert_eq!(
        std::fs::read_to_string(legacy.join("identity_private_key.pem")).unwrap(),
        original.private_key_pem
    );
    let other = config(root.path(), "two.example");
    let handle = runtime::start(other).unwrap();
    runtime::stop(handle).unwrap();
    assert_eq!(
        std::fs::read_to_string(legacy.join("identity_private_key.pem")).unwrap(),
        original.private_key_pem
    );
    assert_eq!(db.list_followers(100, None).unwrap().total, 1);
    let dirs = std::fs::read_dir(root.path().join("accounts"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(dirs.len(), 1);
    assert_ne!(
        std::fs::read_to_string(dirs[0].path().join("identity_private_key.pem")).unwrap(),
        original.private_key_pem
    );
    let mut wrong = cfg;
    wrong.bind = format!("127.0.0.1:{}", port());
    wrong.identity_private_key_pem =
        Some(fedi3_protocol::crypto::rsa_generate_private_pem().unwrap());
    assert!(runtime::start(wrong).is_err());
    assert_eq!(
        std::fs::read_to_string(legacy.join("identity_private_key.pem")).unwrap(),
        original.private_key_pem
    );
}

#[test]
fn another_identity_is_set_aside_only_when_asked_and_never_deleted() {
    let root = fedi3_core::test_support::TempDir::new("set-aside-identity");
    let cfg = config(root.path(), "one.example");
    let handle = runtime::start(cfg.clone()).unwrap();
    runtime::stop(handle).unwrap();
    let accounts = root.path().join("accounts");
    let dirs = || {
        let mut dirs: Vec<_> = std::fs::read_dir(&accounts)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        dirs.sort();
        dirs
    };
    let old_dir = dirs().remove(0);
    let old_key = std::fs::read_to_string(old_dir.join("identity_private_key.pem")).unwrap();

    let pem = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let mut login = cfg.clone();
    login.bind = format!("127.0.0.1:{}", port());
    login.identity_private_key_pem = Some(pem.clone());
    let refused = runtime::start(login.clone()).unwrap_err().to_string();
    assert!(refused.contains("different identity"), "{refused}");
    assert_eq!(dirs(), vec![old_dir.clone()]);

    login.set_aside_other_identity = true;
    let handle = runtime::start(login.clone()).unwrap();
    runtime::stop(handle).unwrap();
    let now = dirs();
    assert_eq!(now.len(), 2);
    let aside = now
        .iter()
        .find(|d| d.file_name().unwrap().to_string_lossy().starts_with("old."))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(aside.join("identity_private_key.pem")).unwrap(),
        old_key
    );
    assert!(aside.join("fedi3.db").exists());
    assert_eq!(
        std::fs::read_to_string(old_dir.join("identity_private_key.pem"))
            .unwrap()
            .trim(),
        pem.trim()
    );

    // The same identity again: nothing else is moved.
    login.bind = format!("127.0.0.1:{}", port());
    let handle = runtime::start(login).unwrap();
    runtime::stop(handle).unwrap();
    assert_eq!(dirs().len(), 2);
}

#[test]
fn storage_key_encrypts_the_account_key_of_an_existing_install_and_is_required_afterwards() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let root = fedi3_core::test_support::TempDir::new("sealed-account-storage");
    let mut cfg = config(root.path(), "one.example");
    let dir = || {
        std::fs::read_dir(root.path().join("accounts"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    };

    // An install made by an older client: keys in the clear.
    let handle = runtime::start(cfg.clone()).unwrap();
    runtime::stop(handle).unwrap();
    let clear = std::fs::read_to_string(dir().join("identity_private_key.pem")).unwrap();
    let public = fedi3_protocol::crypto::rsa_public_pem(&clear).unwrap();

    // The updated client hands over the device key: same identity, no clear file.
    cfg.storage_key_b64 = Some(B64.encode([9u8; 32]));
    for _ in 0..2 {
        let handle = runtime::start(cfg.clone()).unwrap();
        runtime::stop(handle).unwrap();
        assert!(!dir().join("identity_private_key.pem").exists());
        assert!(!dir().join("p2p_keypair.pb").exists());
        assert!(dir().join("identity_private_key.enc").exists());
        let db = SocialDb::open(dir().join("fedi3.db")).unwrap();
        assert_eq!(
            db.get_local_meta("account_public_key").unwrap().as_deref(),
            Some(public.as_str())
        );
    }

    // The same account imported again (backup, linked device) is accepted,
    // another identity is refused.
    let mut same = cfg.clone();
    same.identity_private_key_pem = Some(clear.clone());
    let handle = runtime::start(same).unwrap();
    runtime::stop(handle).unwrap();
    let mut other = cfg.clone();
    other.identity_private_key_pem =
        Some(fedi3_protocol::crypto::rsa_generate_private_pem().unwrap());
    assert!(runtime::start(other).is_err());

    // Without the device key, or with another one, the core refuses to start
    // and never replaces the identity.
    let sealed = std::fs::read(dir().join("identity_private_key.enc")).unwrap();
    let mut locked = cfg.clone();
    locked.storage_key_b64 = None;
    assert!(runtime::start(locked).is_err());
    let mut wrong = cfg.clone();
    wrong.storage_key_b64 = Some(B64.encode([1u8; 32]));
    assert!(runtime::start(wrong).is_err());
    assert_eq!(
        std::fs::read(dir().join("identity_private_key.enc")).unwrap(),
        sealed
    );
    assert!(!dir().join("identity_private_key.pem").exists());
}
