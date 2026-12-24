//! Reads the settings and refuses to start with unsafe ones.
use crate::auth::{Access, Keys, Password, WebAuth};
use crate::time;
use jiff::civil::Date;

const KEY_MIN: usize = 32;

pub struct Config {
    pub data: String,
    pub web_dir: String,
    pub addr: String,
    pub today: Option<Date>,
    /// Off in development: made-up quotes are never asked about on the network.
    pub live_prices: bool,
    pub keys: Keys,
    web: Web,
}
enum Web {
    Open,
    Access(Access),
    Password(String),
}
impl Config {
    /// The password pass is signed with a secret kept in the database, so this step comes after opening it.
    pub fn into_parts(self, secret: Vec<u8>) -> (WebAuth, Keys, Option<Date>) {
        let web = match self.web {
            Web::Open => WebAuth::Open,
            Web::Access(a) => WebAuth::Access(a),
            Web::Password(p) => WebAuth::Password(Password::new(p, secret)),
        };
        (web, self.keys, self.today)
    }
}

pub fn load(env: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty());
    // Each secret is given directly or in a file: NAME or NAME_FILE.
    let secret = |k: &str| match var(&format!("{k}_FILE")) {
        Some(f) => std::fs::read_to_string(f)
            .map(|s| Some(s.trim().to_string()).filter(|s| !s.is_empty()))
            .map_err(|_| format!("No puedo leer el fichero de {k}_FILE.")),
        None => Ok(var(k)),
    };
    let dev = var("APP_DEV").as_deref() == Some("1");
    let password = secret("APP_PASSWORD")?;
    let (iphone, fino, dot) = (
        secret("APP_IPHONE_KEY")?,
        secret("APP_FINO_KEY")?,
        secret("APP_DOT_KEY")?,
    );

    let keys = [
        ("APP_IPHONE_KEY", &iphone),
        ("APP_FINO_KEY", &fino),
        ("APP_DOT_KEY", &dot),
    ];
    for (name, key) in keys {
        if key.as_ref().is_some_and(|k| k.chars().count() < KEY_MIN) {
            return Err(format!("{name} necesita al menos {KEY_MIN} caracteres."));
        }
    }
    let secrets = [&password, &iphone, &fino, &dot];
    for (i, a) in secrets.iter().enumerate() {
        if a.is_some() && secrets[i + 1..].contains(a) {
            return Err("Las claves y la contraseña tienen que ser todas distintas.".into());
        }
    }

    let team = var("APP_ACCESS_TEAM_DOMAIN");
    let (aud, mcp_aud) = (var("APP_ACCESS_AUD"), var("APP_ACCESS_MCP_AUD"));
    if aud.is_some() && aud == mcp_aud {
        return Err("La web y /mcp necesitan aplicaciones distintas de Cloudflare Access.".into());
    }
    if team.is_none() && (aud.is_some() || mcp_aud.is_some())
        || team.is_some() && aud.is_none() && mcp_aud.is_none()
    {
        return Err("Cloudflare Access necesita APP_ACCESS_TEAM_DOMAIN y APP_ACCESS_AUD o APP_ACCESS_MCP_AUD.".into());
    }
    let web = match (team.as_deref().zip(aud), password) {
        (Some((team, aud)), None) => Web::Access(Access::new(team, aud)),
        (None, Some(p)) if p.chars().count() < Password::MIN => {
            return Err(format!(
                "APP_PASSWORD necesita al menos {} caracteres.",
                Password::MIN
            ))
        }
        (None, Some(p)) => Web::Password(p),
        (None, None) if dev => Web::Open,
        (None, None) => {
            return Err("Falta APP_PASSWORD. Sin ella no arranco: la web quedaría abierta.".into())
        }
        (Some(_), Some(_)) => {
            return Err(
                "Elige una forma de entrar: APP_PASSWORD o Cloudflare Access, no las dos.".into(),
            )
        }
    };
    let today = match var("APP_TODAY").filter(|_| dev) {
        Some(d) => Some(
            time::parse_date(d.trim())
                .ok_or_else(|| "APP_TODAY se escribe como 2026-12-22.".to_string())?,
        ),
        None => None,
    };
    Ok(Config {
        data: var("APP_DATA").unwrap_or("/data".into()),
        web_dir: var("APP_WEB").unwrap_or("/app/web".into()),
        addr: var("APP_ADDR").unwrap_or("0.0.0.0:8080".into()),
        today,
        live_prices: !dev,
        keys: Keys {
            iphone,
            fino,
            dot,
            dot_access: team.zip(mcp_aud).map(|(t, a)| Access::new(&t, a)),
        },
        web,
    })
}
