# Warren Tunnels

A small desktop app for Fedora that opens and closes AWS Session Manager tunnels to RDS databases, so you can connect to them from DataGrip (or any other client) on `127.0.0.1`.

![icon](packaging/warren-tunnels.svg)

## Why

I reach a few private databases through Session Manager port forwards. Running them from a bash function meant a terminal window I couldn't close, every tunnel opening at once, Ctrl-C closing all of them, and tunnels that died silently when the session dropped.

Warren Tunnels moves that into a window:

- Runs startup checks first (for example `aws sso login`) and shows whether each one passed or failed.
- Opens every tunnel once the checks pass, and lets you open or close each one on its own.
- Reconnects test tunnels when they drop, with backoff. Prod tunnels stay down until you reopen them.
- Pauses and shows a **Log in** button when the AWS session expires, instead of opening a browser on its own.
- Closes every tunnel when you close the window or the app is killed.

The GUI only manages tunnels. Hosts, ports and profiles are compiled in from a config file, so changing them means a rebuild.

## Requirements

- Fedora (the app is packaged as an RPM)
- [AWS CLI v2](https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html) and the [Session Manager plugin](https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html)
- An AWS SSO profile (`aws configure sso --profile <name>`) with access to SSM, EC2 and RDS
- A NAT or bastion instance in the VPC that Session Manager can reach, identified by its `Name` tag
- Rust, installed with [rustup](https://rustup.rs), to build the app

## Configure

```sh
cp config.example.json config.json
```

```json
{
  "aws_profile": "my-sso-profile",
  "region": "eu-west-1",
  "nat_name": "my-nat-instance",
  "tunnels": [
    { "rds_id": "main-db", "port": 3307, "env": "prod" },
    { "rds_id": "main-db-test", "port": 3308, "env": "test" }
  ]
}
```

| Field | Meaning |
|---|---|
| `aws_profile` | The SSO profile every AWS command runs with |
| `region` | The AWS region of the databases |
| `nat_name` | The `Name` tag of the instance the tunnels go through |
| `rds_id` | The RDS instance identifier. Its endpoint is looked up when the tunnel opens |
| `port` | The local port to connect to on `127.0.0.1` |
| `env` | `prod` or `test`. Prod is shown in red and never reconnects on its own |

`config.json` is git-ignored. It is read when the app is **built**, not when it runs, and its values end up inside the binary and the RPM. Don't share either.

The startup checks are in [src/config.rs](src/config.rs) (`STARTUP`). Each one is a bash command that passes on exit code 0.

## Build and install

```sh
sudo dnf install rpm-build
./scripts/build-rpm.sh
sudo dnf install ~/rpmbuild/RPMS/x86_64/warren-tunnels-*.rpm
```

Then launch **Warren Tunnels** from the app menu.

The first build takes a few minutes. Later builds reuse compiled dependencies from `target/rpm`.

To ship a change, bump `version` in `Cargo.toml`, rebuild, and run `sudo dnf upgrade` with the new RPM. To rebuild the same version, use `sudo dnf reinstall` instead. To remove the app, run `sudo dnf remove warren-tunnels`.

## Run from source

```sh
cargo run                       # the GUI
cargo run -- list               # print the config
cargo run -- start              # run the startup checks in the terminal
cargo run -- open <rds-id>      # open one tunnel; Enter or Ctrl-C closes it
```

## Other uses

Anything you reach through a Session Manager port forward works the same way. The tunnel script, [scripts/db-tunnel.sh](scripts/db-tunnel.sh), already accepts `host:port` as well as an RDS id, so with a small change to the config format the app could also forward to:

- ElastiCache (Redis or Memcached), OpenSearch, or other managed services in private subnets
- Internal web UIs and admin panels with no public endpoint
- SSH on private instances, by forwarding port 22 to a local port

More generally, it's a template for any "run some checks, then keep a few long-running commands alive" tool. Swap the startup steps and the tunnel command for your own.
