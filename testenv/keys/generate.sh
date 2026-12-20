#!/bin/sh
# Regenerates every key in this folder. TEST-ONLY keys: they guard nothing but the local testenv
# containers and must never be used anywhere else. Regenerating changes the host key fingerprints.
#
# From the repository root:
#   docker run --rm -v "$PWD/testenv/keys:/keys" -w /keys debian:trixie-slim \
#     sh -c 'apt-get update -qq && apt-get install -y -qq openssh-client >/dev/null && sh generate.sh'
set -eu
cd "$(dirname "$0")"

rm -rf hostkeys id_ed25519 id_ed25519.pub id_rsa id_rsa.pub \
    id_ed25519_passphrase id_ed25519_passphrase.pub id_cert id_cert.pub id_cert-cert.pub \
    user_ca user_ca.pub

# Login keys of the test users (authorized on every server).
ssh-keygen -q -t ed25519 -N '' -C 'tester@moorline-testenv' -f id_ed25519
ssh-keygen -q -t rsa -b 3072 -N '' -C 'tester-rsa@moorline-testenv' -f id_rsa
ssh-keygen -q -t ed25519 -N "$(cat passphrase)" -C 'tester-passphrase@moorline-testenv' \
    -f id_ed25519_passphrase

# A key that is NOT in authorized_keys: it logs in only with its certificate from the user CA.
ssh-keygen -q -t ed25519 -N '' -C 'moorline-testenv user CA' -f user_ca
ssh-keygen -q -t ed25519 -N '' -C 'tester-cert@moorline-testenv' -f id_cert
ssh-keygen -q -s user_ca -I moorline-testenv-tester -n tester,fishuser,tcshuser \
    -V always:forever id_cert.pub

# Fixed host keys, so fingerprints stay the same across rebuilds and machines.
for server in bastion target-a target-b; do
    mkdir -p "hostkeys/$server"
    ssh-keygen -q -t ed25519 -N '' -C "$server" -f "hostkeys/$server/ssh_host_ed25519_key"
    ssh-keygen -q -t rsa -b 3072 -N '' -C "$server" -f "hostkeys/$server/ssh_host_rsa_key"
done
chmod 600 id_ed25519 id_rsa id_ed25519_passphrase id_cert user_ca hostkeys/*/*_key
