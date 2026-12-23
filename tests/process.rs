//! The real program: it refuses unsafe settings and keeps the data on disk across restarts.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

const A: &str = "made-up-key-a-000000000000000000000";
const B: &str = "made-up-key-b-000000000000000000000";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("expenses-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn command(dir: &PathBuf, env: &[(&str, &str)]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_server"));
    c.env_clear()
        .env("APP_DATA", dir)
        .env("APP_ADDR", "127.0.0.1:0")
        .env("APP_WEB", dir)
        .envs(env.iter().copied())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

struct Server(Child, String);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start(dir: &PathBuf, env: &[(&str, &str)]) -> Server {
    let mut child = command(dir, env).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let address = line
        .trim()
        .strip_prefix("Escuchando en ")
        .expect("did not start")
        .to_string();
    Server(child, format!("http://{address}"))
}

/// The settings are refused: the program ends by itself and says why.
fn refused(dir: &PathBuf, env: &[(&str, &str)], why: &str) {
    let mut child = command(dir, env).spawn().unwrap();
    for _ in 0..200 {
        if let Some(status) = child.try_wait().unwrap() {
            let mut error = String::new();
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut error)
                .unwrap();
            assert!(!status.success() && error.contains(why), "{env:?}: {error}");
            assert!(
                !error.contains(A) && !error.contains(B),
                "a key was printed"
            );
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let _ = child.kill();
    panic!("started with {env:?}");
}

#[test]
fn unsafe_settings_do_not_start() {
    let dir = folder("settings");
    let dev = ("APP_DEV", "1");
    refused(&dir, &[], "APP_PASSWORD");
    refused(&dir, &[("APP_PASSWORD", "corta")], "12");
    refused(&dir, &[dev, ("APP_IPHONE_KEY", "corta")], "32");
    refused(&dir, &[dev, ("APP_DOT_KEY", &A[..31])], "32");
    for (x, y) in [
        ("APP_IPHONE_KEY", "APP_FINO_KEY"),
        ("APP_IPHONE_KEY", "APP_DOT_KEY"),
        ("APP_FINO_KEY", "APP_DOT_KEY"),
        ("APP_PASSWORD", "APP_DOT_KEY"),
    ] {
        refused(&dir, &[dev, (x, A), (y, A)], "distintas");
    }
    let file = dir.join("key");
    std::fs::write(&file, format!("{A}\n")).unwrap();
    refused(
        &dir,
        &[
            dev,
            ("APP_FINO_KEY_FILE", file.to_str().unwrap()),
            ("APP_DOT_KEY", A),
        ],
        "distintas",
    );
    refused(
        &dir,
        &[dev, ("APP_FINO_KEY_FILE", "/no-existe")],
        "APP_FINO_KEY_FILE",
    );
    let team = ("APP_ACCESS_TEAM_DOMAIN", "equipo.cloudflareaccess.com");
    refused(
        &dir,
        &[team, ("APP_ACCESS_AUD", "x"), ("APP_ACCESS_MCP_AUD", "x")],
        "distintas",
    );
    refused(
        &dir,
        &[
            team,
            ("APP_ACCESS_AUD", "x"),
            ("APP_PASSWORD", "una frase larga"),
        ],
        "no las dos",
    );
    refused(&dir, &[("APP_ACCESS_AUD", "x")], "APP_ACCESS_TEAM_DOMAIN");
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn data_survives_a_restart_and_is_copied() {
    let dir = folder("restart");
    let file = dir.join("key");
    std::fs::write(&file, format!("{A}\n")).unwrap();
    let env = [
        ("APP_PASSWORD", "una frase larga"),
        ("APP_IPHONE_KEY_FILE", file.to_str().unwrap()),
        ("APP_FINO_KEY", B),
    ];
    let http = reqwest::Client::new();
    let body = json!({"merchant": "Tienda Ficticia", "amount": "3,00 €", "occurred_at": "2026-12-20T10:00:00"}).to_string();
    let send = |url: String| {
        http.post(format!("{url}/ingest"))
            .bearer_auth(A)
            .body(body.clone())
            .send()
    };
    let sign_in = |url: String| {
        http.post(format!("{url}/api/session"))
            .header("content-type", "application/json")
            .body(json!({"password": "una frase larga"}).to_string())
            .send()
    };

    let first = start(&dir, &env);
    assert!(send(first.1.clone()).await.unwrap().status().is_success());
    let cookie = sign_in(first.1.clone()).await.unwrap().headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    drop(first); // Killed, not asked to stop: what was answered must already be on disk.

    let second = start(&dir, &env);
    assert!(send(second.1.clone()).await.unwrap().status().is_success());
    let list: Value = http
        .get(format!("{}/api/payments", second.1))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        list["items"].as_array().unwrap().len(),
        1,
        "the retry after the restart is still a retry"
    );
    assert_eq!(list["items"][0]["receipts"].as_array().unwrap().len(), 1);
    assert!(http
        .get(format!("{}/health", second.1))
        .send()
        .await
        .unwrap()
        .status()
        .is_success());

    // The first copy is made at start.
    let copies = || {
        std::fs::read_dir(dir.join("copias"))
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.path())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    for _ in 0..100 {
        if copies()
            .iter()
            .any(|p| p.extension().is_some_and(|e| e == "db"))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let copy = copies()
        .into_iter()
        .find(|p| p.extension().is_some_and(|e| e == "db"))
        .expect("a copy");
    assert!(app::store::open(copy.to_str().unwrap()).is_ok());
    drop(second);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_newer_database_is_left_alone() {
    let dir = folder("newer");
    let path = dir.join("app.db");
    app::store::open(path.to_str().unwrap())
        .unwrap()
        .execute_batch("PRAGMA user_version=99")
        .unwrap();
    refused(&dir, &[("APP_DEV", "1")], "más nueva");
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn starting_accounts_are_imported_once_printing_only_the_count() {
    use std::io::Write;
    let dir = folder("import");
    let import = |input: &str| {
        let mut child = command(&dir, &[])
            .arg("import-accounts")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    };
    let accounts = json!([{"name": "Cuenta Secreta", "group": "daily", "cents": 987654, "at": "2026-01-01T12:00:00+01:00"}]).to_string();
    assert_eq!(
        import(&accounts),
        (true, "Cuentas creadas: 1\n".into(), String::new())
    );
    let (ok, out, error) = import(&accounts);
    assert!(
        !ok && out.is_empty() && error.contains("Ya hay cuentas"),
        "{error}"
    );
    assert!(!error.contains("Secreta") && !error.contains("987"));

    // The server finds them, and they are still there after it restarts.
    let env = [("APP_DEV", "1")];
    for _ in 0..2 {
        let server = start(&dir, &env);
        let body: Value = reqwest::get(format!("{}/api/networth", server.1))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(body["total_cents"], 987654);
        assert_eq!(body["history"].as_array().unwrap().len(), 1);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
