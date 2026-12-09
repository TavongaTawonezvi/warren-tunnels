#!/bin/sh
# Opens a local port to a database, or to any host and port inside the VPC,
# through a Session Manager port forward on the NAT instance.
#
# Copied from FrancDev infrastructure/scripts/db-tunnel.sh. Region and NAT name
# come from the environment so nothing company-specific lives in this repo.
#
# Usage: AWS_PROFILE=... AWS_REGION=... NAT_NAME=... sh scripts/db-tunnel.sh <db-instance-id | host:port> [local-port]
set -eu

region=${AWS_REGION:?AWS_REGION is not set}
nat_name=${NAT_NAME:?NAT_NAME is not set}
target=${1:?Usage: db-tunnel.sh <db-instance-id | host:port> [local-port]}

case "$target" in
  *:*)
    host=${target%:*}
    port=${target##*:}
    ;;
  *)
    endpoint=$(aws rds describe-db-instances --region "$region" --db-instance-identifier "$target" \
      --query 'DBInstances[0].Endpoint.[Address,Port]' --output text)
    host=$(printf '%s' "$endpoint" | cut -f1)
    port=$(printf '%s' "$endpoint" | cut -f2)
    ;;
esac
local_port=${2:-$port}

# The NAT instance is in an Auto Scaling group, so its id changes when it is replaced.
nat=$(aws ec2 describe-instances --region "$region" \
  --filters "Name=tag:Name,Values=$nat_name" Name=instance-state-name,Values=running \
  --query 'Reservations[0].Instances[0].InstanceId' --output text)
[ "$nat" != "None" ] || { echo "No running $nat_name instance" >&2; exit 1; }

echo "Forwarding 127.0.0.1:$local_port to $host:$port through $nat"
exec aws ssm start-session --region "$region" --target "$nat" \
  --document-name AWS-StartPortForwardingSessionToRemoteHost \
  --parameters "{\"host\":[\"$host\"],\"portNumber\":[\"$port\"],\"localPortNumber\":[\"$local_port\"]}"
