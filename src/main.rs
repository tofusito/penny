use app::{config, prices, router, store, wealth, App};
use std::{
    env, fs,
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

type Any = Box<dyn std::error::Error>;
const COPIES: usize = 14;

/// One backup a day, consistent even during writes. The last 14 are kept.
fn backup(app: &App, dir: &Path) -> Result<(), Any> {
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("app-{}.db", app.now().today));
    if !target.exists() {
        let tmp = dir.join("en-curso.tmp");
        let _ = fs::remove_file(&tmp);
        app.db()
            .execute("VACUUM INTO ?", [tmp.to_str().ok_or("ruta no válida")?])?;
        fs::rename(&tmp, &target)?;
    }
    let mut all: Vec<_> = fs::read_dir(dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("app-") && n.ends_with(".db"))
        })
        .collect();
    all.sort();
    for old in all.iter().rev().skip(COPIES) {
        fs::remove_file(old)?;
    }
    Ok(())
}

/// Writes down today's balances and, with a reader, brings prices up to date.
async fn hourly(app: Arc<App>, reader: Option<prices::Web>) {
    let mut tick = tokio::time::interval(Duration::from_secs(3600));
    loop {
        tick.tick().await;
        let now = app.now();
        let today = now.today;
        if store::due_debits(&mut app.db(), now).is_err() {
            eprintln!("No se han podido apuntar los recibos de hoy.");
        }
        if wealth::snapshot(&mut app.db(), today).is_err() {
            eprintln!("No se ha podido guardar el historial de hoy.");
        }
        if let Some(reader) = &reader {
            prices::refresh(&app, reader, jiff::Timestamp::now().as_second()).await;
        }
    }
}

/// The starting accounts, from standard input. Only the count is ever printed.
fn import() -> Result<(), Any> {
    let dir = env::var("APP_DATA")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or("/data".into());
    let mut json = String::new();
    std::io::stdin()
        .take(64 * 1024)
        .read_to_string(&mut json)
        .map_err(|_| "No puedo leer las cuentas.")?;
    let mut db = store::open(&format!("{dir}/app.db"))?;
    let now = App::clock(None);
    let count = wealth::import(&mut db, now, &json).map_err(|e| e.1)?;
    wealth::snapshot(&mut db, now.today).map_err(|e| e.1)?;
    println!("Cuentas creadas: {count}");
    Ok(())
}

async fn run() -> Result<(), Any> {
    match env::args().nth(1).as_deref() {
        None => {}
        Some("import-accounts") => return import(),
        Some(_) => return Err("Orden desconocida. Solo existe import-accounts.".into()),
    }
    let config = config::load(|k| env::var(k).ok())?;
    let (dir, web_dir, addr) = (
        config.data.clone(),
        config.web_dir.clone(),
        config.addr.clone(),
    );
    let reader = config.live_prices.then(prices::Web::new);
    let mut db = store::open(&format!("{dir}/app.db"))?;
    let secret = store::session_key(&db)?;
    let (web, keys, fixed_today) = config.into_parts(secret);
    store::due_debits(&mut db, App::clock(fixed_today)).map_err(|e| e.1)?;
    let app = Arc::new(App {
        db: Mutex::new(db),
        web,
        keys,
        fixed_today,
    });

    tokio::spawn(hourly(app.clone(), reader));

    let copier = app.clone();
    tokio::spawn(async move {
        let dir = Path::new(&dir).join("copias");
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = backup(&copier, &dir) {
                eprintln!("La copia diaria ha fallado: {e}");
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("Escuchando en {}", listener.local_addr()?);
    axum::serve(listener, router(app, &web_dir))
        .with_graceful_shutdown(async {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("SIGTERM");
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        })
        .await?;
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
