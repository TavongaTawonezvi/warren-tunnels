use serde::Deserialize;
use std::env;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    aws_profile: String,
    region: String,
    nat_name: String,
    tunnels: Vec<TunnelEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TunnelEntry {
    rds_id: String,
    port: u16,
    env: EnvName,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
enum EnvName {
    Prod,
    Test,
}

fn main() {
    println!("cargo::rerun-if-changed=config.json");

    let text = fs::read_to_string("config.json")
        .unwrap_or_else(|_| panic!("no config.json: copy config.example.json to config.json and fill it in"));
    let config: Config =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("config.json: {e}"));

    let mut ports = Vec::new();
    for tunnel in &config.tunnels {
        if ports.contains(&tunnel.port) {
            panic!("config.json: port {} is used twice", tunnel.port);
        }
        ports.push(tunnel.port);
    }

    let mut code = String::new();
    code.push_str(&format!("pub const AWS_PROFILE: &str = {:?};\n", config.aws_profile));
    code.push_str(&format!("pub const REGION: &str = {:?};\n", config.region));
    code.push_str(&format!("pub const NAT_NAME: &str = {:?};\n", config.nat_name));
    code.push_str("pub const TUNNELS: &[Tunnel] = &[\n");
    for t in &config.tunnels {
        code.push_str(&format!(
            "    Tunnel {{ rds_id: {:?}, port: {}, env: Env::{:?} }},\n",
            t.rds_id, t.port, t.env
        ));
    }
    code.push_str("];\n");

    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("config.rs");
    fs::write(out, code).unwrap();
}
