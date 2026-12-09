#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Env {
    Prod,
    Test,
}

#[derive(Debug)]
pub struct Tunnel {
    pub rds_id: &'static str,
    pub port: u16,
    pub env: Env,
}

#[derive(Debug)]
pub struct Step {
    pub name: &'static str,
    pub command: &'static str,
}

pub const STARTUP: &[Step] = &[
    Step {
        name: "SSM plugin",
        command: "command -v session-manager-plugin",
    },
    Step {
        name: "AWS session",
        command: "aws sts get-caller-identity >/dev/null 2>&1 || aws sso login",
    },
];

pub const SCRIPT_ENV: [(&str, &str); 3] = [
    ("AWS_PROFILE", AWS_PROFILE),
    ("AWS_REGION", REGION),
    ("NAT_NAME", NAT_NAME),
];

include!(concat!(env!("OUT_DIR"), "/config.rs"));
