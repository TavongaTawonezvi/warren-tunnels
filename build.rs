use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=.env");

    let text = fs::read_to_string(".env")
        .unwrap_or_else(|_| panic!("no .env found: copy .env.example to .env and fill it in"));

    let mut profile = None;
    let mut tunnels = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            panic!(".env: expected KEY=value, got `{line}`");
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "AWS_PROFILE" => profile = Some(value.to_string()),
            "TUNNELS" => tunnels = Some(value.to_string()),
            other => panic!(".env: unknown key `{other}`"),
        }
    }

    let profile = profile.expect(".env: AWS_PROFILE is missing");
    let tunnels = tunnels.expect(".env: TUNNELS is missing");

    let mut code = String::new();
    code.push_str(&format!("pub const AWS_PROFILE: &str = {profile:?};\n"));
    code.push_str("pub const TUNNELS: &[Tunnel] = &[\n");

    let mut ports = Vec::new();
    for entry in tunnels.split(',') {
        let parts: Vec<&str> = entry.trim().split(':').collect();
        let [rds_id, port, env] = parts[..] else {
            panic!(".env: tunnel `{entry}` should be rds-id:port:env");
        };
        let port: u16 = port
            .parse()
            .unwrap_or_else(|_| panic!(".env: `{port}` in `{entry}` is not a port"));
        let env = match env {
            "prod" => "Env::Prod",
            "test" => "Env::Test",
            _ => panic!(".env: env in `{entry}` must be prod or test"),
        };
        if ports.contains(&port) {
            panic!(".env: port {port} is used twice");
        }
        ports.push(port);
        code.push_str(&format!(
            "    Tunnel {{ rds_id: {rds_id:?}, port: {port}, env: {env} }},\n"
        ));
    }
    code.push_str("];\n");

    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("config.rs");
    fs::write(out, code).unwrap();
}
