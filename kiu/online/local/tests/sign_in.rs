//! Steam and Discord sign-in as the service really does it, against the
//! stand-ins. The real providers are never contacted.

mod common;

use common::World;
use uprising_contract::ProviderName::{Discord, Steam};
use uprising_local::client::parameter;

fn set(url: &str, name: &str, value: &str) -> String {
    let (base, query) = url.split_once('?').unwrap();
    let pairs = form_urlencoded::parse(query.as_bytes()).map(|(key, old)| match key == name {
        true => (key, value.to_owned().into()),
        false => (key, old),
    });
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    format!("{base}?{query}")
}

fn without(url: &str, name: &str) -> String {
    let (base, query) = url.split_once('?').unwrap();
    let kept = form_urlencoded::parse(query.as_bytes()).filter(|(key, _)| key != name);
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(kept)
        .finish();
    format!("{base}?{query}")
}

#[test]
fn either_provider_and_both_linked() {
    let world = World::new("linked");
    let client = &world.client;
    let steam = client.sign_in(Steam, "0");
    // names need a Steam key, Discord tells
    assert_eq!(steam.account.identities[0].display_name, None);
    let link = |provider, account, session: &str| {
        client.sign_in_with(provider, account, Some(session), |same| same)
    };
    let linked = link(Discord, "1", &steam.session_token).unwrap();
    assert_eq!(linked.account.account_id, steam.account.account_id);
    let names: Vec<_> = linked
        .account
        .identities
        .iter()
        .map(|identity| identity.display_name.as_deref())
        .collect();
    assert!(names.contains(&Some("Synthetic Palutena")), "{names:?}");
    assert_eq!(
        client.sign_in(Discord, "1").account.account_id,
        steam.account.account_id
    );
    let other = client.sign_in(Steam, "2");
    assert_ne!(other.account.account_id, steam.account.account_id);
    assert_eq!(
        link(Discord, "1", &other.session_token).err().unwrap(),
        "identity_taken"
    );
    // Discord's tokens were handed back right away
    assert_eq!(world.providers().discord_tokens(), (0, 3));
}

#[test]
fn a_changed_steam_answer_is_refused() {
    let world = World::new("steam");
    let client = &world.client;
    // a good answer to another sign-in
    let started = client.start(Steam, None).unwrap();
    let other = client
        .browse(&format!("{}&account=1", started.authorize_url))
        .unwrap();
    let of_other = |name: &str| parameter(&other, name).unwrap();
    let identity = of_other("openid.claimed_id");
    let try_with =
        |tamper: &dyn Fn(String) -> String| client.sign_in_with(Steam, "0", None, tamper).err();
    let someone_else = |url: String| {
        set(
            &set(&url, "openid.claimed_id", &identity),
            "openid.identity",
            &identity,
        )
    };
    let changes: [(&str, &dyn Fn(String) -> String); 13] = [
        ("somebody else's ID", &someone_else),
        ("one of the two IDs", &|url| {
            set(&url, "openid.identity", &identity)
        }),
        ("another host's ID", &|url| {
            set(
                &set(
                    &url,
                    "openid.claimed_id",
                    "https://evil.test/openid/id/70000000000000001",
                ),
                "openid.identity",
                "https://evil.test/openid/id/70000000000000001",
            )
        }),
        ("another provider", &|url| {
            set(&url, "openid.op_endpoint", "https://evil.test/openid/login")
        }),
        ("another return address", &|url| {
            set(&url, "openid.return_to", "https://evil.test/")
        }),
        ("an old nonce", &|url| {
            set(&url, "openid.response_nonce", "2020-01-01T00:00:00Zx")
        }),
        ("no signature", &|url| without(&url, "openid.sig")),
        ("a made-up signature", &|url| {
            set(&url, "openid.sig", "AAAA")
        }),
        ("the ID not signed", &|url| {
            set(
                &url,
                "openid.signed",
                "op_endpoint,identity,return_to,response_nonce,assoc_handle",
            )
        }),
        ("a second ID", &|url| format!("{url}&openid.claimed_id=x")),
        ("something twice", &|url| {
            format!("{url}&openid.extra=1&openid.extra=2")
        }),
        ("no answer at all", &|url| {
            url.split_once('?').unwrap().0.to_owned()
                + "?state="
                + &parameter(&url, "state").unwrap()
        }),
        // the whole of another answer, sent back with this sign-in's state
        ("another sign-in's answer", &|url| {
            set(&other, "state", &parameter(&url, "state").unwrap())
        }),
    ];
    for (what, tamper) in changes {
        assert_eq!(try_with(tamper).as_deref(), Some("invalid"), "{what}");
    }
    assert_eq!(
        try_with(&|url| without(&url, "state")).as_deref(),
        Some("status 403")
    );
    assert_eq!(
        try_with(&|url| set(&url, "state", "forged")).as_deref(),
        Some("status 403")
    );
    // and untouched it is fine
    assert_eq!(try_with(&|url| url), None);
}

#[test]
fn a_changed_discord_answer_is_refused() {
    let world = World::new("discord");
    let client = &world.client;
    let started = client.start(Discord, None).unwrap();
    let other = client
        .browse(&format!("{}&account=1", started.authorize_url))
        .unwrap();
    let code = parameter(&other, "code").unwrap();
    let try_with =
        |tamper: &dyn Fn(String) -> String| client.sign_in_with(Discord, "0", None, tamper).err();
    let changes: [(&str, &dyn Fn(String) -> String); 6] = [
        // PKCE ties a code to the sign-in it was asked for
        ("another sign-in's code", &|url| set(&url, "code", &code)),
        ("a made-up code", &|url| set(&url, "code", "AAAA")),
        ("no code", &|url| without(&url, "code")),
        ("two codes", &|url| format!("{url}&code=x")),
        ("another issuer", &|url| {
            set(&url, "iss", "https://evil.test")
        }),
        ("no issuer", &|url| without(&url, "iss")),
    ];
    for (what, tamper) in changes {
        assert_eq!(try_with(tamper).as_deref(), Some("invalid"), "{what}");
    }
    assert_eq!(
        try_with(&|url| set(&url, "state", "forged")).as_deref(),
        Some("status 403")
    );
    assert_eq!(try_with(&|url| url), None);
}

#[test]
fn a_callback_works_once_and_only_at_its_own_provider() {
    let world = World::new("once");
    let client = &world.client;
    for (provider, name, other_name) in [(Steam, "steam", "discord"), (Discord, "discord", "steam")]
    {
        let started = client.start(provider, None).unwrap();
        let callback = client
            .browse(&format!("{}&account=0", started.authorize_url))
            .unwrap();
        let elsewhere = callback.replacen(&format!("/{name}"), &format!("/{other_name}"), 1);
        assert_ne!(elsewhere, callback);
        assert_eq!(client.browse(&elsewhere), Err(403), "at the other provider");
        assert!(parameter(&client.browse(&callback).unwrap(), "code").is_some());
        assert_eq!(client.browse(&callback), Err(403), "again");
    }
}

#[test]
fn saying_no_and_a_provider_that_is_away() {
    let mut world = World::new("away");
    for provider in [Steam, Discord] {
        let refused = world
            .client
            .sign_in_with(provider, "cancel", None, |same| same);
        assert_eq!(refused.err().unwrap(), "cancelled");
    }
    let mut callbacks = Vec::new();
    for provider in [Steam, Discord] {
        let started = world.client.start(provider, None).unwrap();
        let page = format!("{}&account=0", started.authorize_url);
        callbacks.push(world.client.browse(&page).unwrap());
    }
    let running = world.running.take().unwrap();
    drop(running.providers);
    for callback in callbacks {
        let back = world.client.browse(&callback).unwrap();
        assert_eq!(parameter(&back, "error").as_deref(), Some("unavailable"));
    }
}
