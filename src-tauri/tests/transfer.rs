//! Handing drives to the phone, between two real rclone configs. No service is contacted.
//! Run `pnpm sidecar` first.

mod common;

use binbo_lib::{
    db::{Account, Db},
    provider::Provider,
    rclone::client::Client,
    transfer,
};
use serde_json::{json, Value};
use tempfile::TempDir;

const TOKEN: &str = r#"{"access_token":"ACCESS","token_type":"Bearer","refresh_token":"REFRESH","expiry":"2030-01-01T00:00:00Z"}"#;

fn database() -> (Db, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let db = Db::open(&folder.path().join("binbo.db")).unwrap();
    (db, folder)
}

async fn create(client: &Client, name: &str, kind: &str, parameters: Value) {
    let params = json!({
        "name": name,
        "type": kind,
        "parameters": parameters,
        "opt": { "obscure": true },
    });
    client.call::<Value>("config/create", params).await.unwrap();
}

async fn config(client: &Client, name: &str) -> Value {
    client
        .call("config/get", json!({ "name": name }))
        .await
        .unwrap()
}

fn names(accounts: &[Account]) -> Vec<&str> {
    accounts.iter().map(|it| it.display_name.as_str()).collect()
}

#[tokio::test]
async fn carries_drives_to_another_device() {
    let (pc, _pc_config) = common::ready_engine().await;
    let (phone, _phone_config) = common::ready_engine().await;
    let (pc, phone) = (pc.client().unwrap(), phone.client().unwrap());
    let ((pc_db, _a), (phone_db, _b)) = (database(), database());

    create(
        &pc,
        "gd_1",
        "drive",
        json!({ "token": TOKEN, "client_id": "id", "client_secret": "secret",
                "scope": "drive", "config_refresh_token": "false" }),
    )
    .await;
    create(
        &pc,
        "mg_2",
        "mega",
        json!({ "user": "a@example.com", "pass": "mega password" }),
    )
    .await;
    create(
        &pc,
        "bb_3_key",
        "b2",
        json!({ "account": "key id", "key": "application key", "hard_delete": "false" }),
    )
    .await;
    create(&pc, "bb_3", "alias", json!({ "remote": "bb_3_key:bucket" })).await;

    let add = |name, remote, provider| pc_db.insert_account(name, remote, provider).unwrap().id;
    let google = add("Work", "gd_1", Provider::Google);
    let mega = add("Mega", "mg_2", Provider::Mega);
    let backblaze = add("Archive", "bb_3", Provider::Backblaze);
    pc_db
        .insert_combined("All", "un_4", &[google, mega])
        .unwrap();
    pc_db
        .set_details(google, "Work", 2, Some("a@example.com"))
        .unwrap();

    let bundle = transfer::export(&pc_db, &pc, &[google, mega, backblaze])
        .await
        .unwrap();
    let (code, mut parts) = transfer::seal(&bundle).unwrap();
    parts.reverse();
    assert!(transfer::open(&parts, "00000000").is_err());
    let typed = format!("{}-{}", &code[..4], &code[4..]).to_lowercase();
    let opened = transfer::open(&parts, &typed).unwrap();
    assert_eq!(
        transfer::import(&phone_db, &phone, opened).await.unwrap(),
        4
    );

    let accounts = phone_db.accounts().unwrap();
    assert_eq!(names(&accounts), ["Work", "Mega", "Archive", "All"]);
    assert_eq!(accounts[0].color_slot, 2);
    assert_eq!(accounts[0].email.as_deref(), Some("a@example.com"));
    assert_eq!(accounts[3].members, [accounts[0].id, accounts[1].id]);

    for name in ["mg_2", "bb_3", "bb_3_key"] {
        assert_eq!(
            config(&phone, name).await,
            config(&pc, name).await,
            "{name}"
        );
    }
    let token = config(&phone, "gd_1").await["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(token.contains("REFRESH") && !token.contains("ACCESS"));

    // A second scan brings the drives up to date without doubling them.
    pc_db.rename_account(mega, "Mega two").unwrap();
    let bundle = transfer::export(&pc_db, &pc, &[google, mega])
        .await
        .unwrap();
    transfer::import(&phone_db, &phone, bundle).await.unwrap();
    assert_eq!(
        names(&phone_db.accounts().unwrap()),
        ["Work", "Mega two", "Archive", "All"]
    );

    // A combined drive goes only with all of its members.
    let bundle = transfer::export(&pc_db, &pc, &[google]).await.unwrap();
    assert_eq!(bundle.drives.len(), 1);
    assert!(transfer::export(&pc_db, &pc, &[]).await.is_err());
}

#[tokio::test]
async fn refuses_what_binbo_would_not_send() {
    let (phone, _config) = common::ready_engine().await;
    let client = phone.client().unwrap();
    let (db, _folder) = database();
    for settings in [
        json!({ "type": "local" }),
        json!({ "type": "alias", "remote": "/data/data" }),
    ] {
        let bundle = serde_json::from_value(json!({ "drives": [{
            "name": "Mine", "remote": "gd_1", "provider": "gdrive", "color": 0,
            "email": null, "remotes": { "gd_1": settings },
        }] }))
        .unwrap();
        assert!(transfer::import(&db, &client, bundle).await.is_err());
    }
    assert!(db.accounts().unwrap().is_empty());
}
