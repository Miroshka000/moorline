# testenv

Three OpenSSH servers in Docker for the e2e tests (`#[ignore = "needs testenv"]`). TEST-ONLY:
fixed keys, a known password and passwordless sudo. Ports are published on 127.0.0.1 only;
docker-in-docker is never published.

```bash
docker compose -f testenv/docker-compose.yml up -d --build --wait
cargo test -p moorline-testkit -- --ignored        # and any crate's e2e tests
docker compose -f testenv/docker-compose.yml down -v
```

| Service | From this machine | Inside the network | What is there |
|---|---|---|---|
| `bastion` | `127.0.0.1:2221` | `bastion:22` | jump host; no docker, no systemd tools |
| `target-a` | `127.0.0.1:2222` | `target-a:22` | docker CLI on its own docker-in-docker with image `testenv/busybox:1` and container `ticker` (prints `tick N` every 2 s); compose project `/srv/compose-demo`; `systemctl`/`journalctl` stubs; passwordless sudo |
| `target-b` | `127.0.0.1:2223` | `target-b:22` | like target-a with an empty docker; users `fishuser` (fish) and `tcshuser` (tcsh) |
| `nginx` | — | `nginx:80` | a page containing `moorline-testenv-nginx` (for `-L` and SOCKS tests) |

All servers: Debian trixie, OpenSSH 10 with PAM (password and keyboard-interactive work),
`internal-sftp`, TCP and agent forwarding, `GatewayPorts clientspecified`, `MaxSessions 64`,
`/var/log/app/app.log` (500 lines), `curl`, `nc`, `tc`. Each server knows the others' host keys
(`/etc/ssh/ssh_known_hosts`), so a forwarded agent can hop from `target-a` to `target-b`.

## Users and keys (`keys/`)

- User `tester` on every server, password in `keys/password`.
- `id_ed25519`, `id_rsa` (RSA 3072) and `id_ed25519_passphrase` (passphrase in `keys/passphrase`)
  are in `authorized_keys`.
- `id_cert` is not: it logs in only with `id_cert-cert.pub`, signed by `user_ca` (principals
  `tester`, `fishuser`, `tcshuser`), which every server trusts.
- Host keys are fixed (`keys/hostkeys/<server>/`), so fingerprints never change.
- `keys/generate.sh` made all of them; running it again changes every fingerprint.

Git does not keep file modes: copy a key and make it owner-only before giving it to `ssh`
(`chmod 600`; on Windows `icacls <file> /inheritance:r /grant:r "%USERNAME%:F"`).

```bash
cp testenv/keys/id_ed25519 /tmp/k && chmod 600 /tmp/k
ssh -i /tmp/k -p 2222 tester@127.0.0.1 hostname
ssh -i /tmp/k -J tester@127.0.0.1:2221 tester@target-b hostname
```

## systemd stub (targets)

`systemctl show|status|is-active|is-enabled|start|stop|restart|reload|enable|disable|list-units`
and `journalctl -u … -n … -o short|short-iso|cat|json --since …` over four units:
`nginx.service`, `ssh.service`, `cron.service` (running) and `app.service` (stopped). Any user
may change a unit. Journal lines start one per minute before container start.

## Network delay and drops

Every SSH server has `NET_ADMIN`. From Rust use `TestEnv::set_netem` / `clear_netem` /
`kill_ssh_sessions`; by hand:

```bash
docker compose -f testenv/docker-compose.yml exec target-b tc qdisc replace dev eth0 root netem delay 50ms
docker compose -f testenv/docker-compose.yml exec target-b tc qdisc del dev eth0 root
```

Remove netem right after a measurement: other tests share the servers. `kill_ssh_sessions` drops
every session on the server, other tests' too: keep such a test in a test binary of its own
(cargo runs test binaries one at a time, tests inside one binary in parallel). When several
people or agents share one testenv, run tests that delay or drop connections on a private copy.

## Running a private copy

A second copy needs its own project name and ports; `moorline_testkit::env::TestEnv` reads the
same variables:

```bash
export MOORLINE_TESTENV_PROJECT=p0-check MOORLINE_TESTENV_BASTION_PORT=2321 \
       MOORLINE_TESTENV_TARGET_A_PORT=2322 MOORLINE_TESTENV_TARGET_B_PORT=2323
docker compose -p "$MOORLINE_TESTENV_PROJECT" -f testenv/docker-compose.yml up -d --build --wait
```

`MOORLINE_TESTENV_HOST` (default `127.0.0.1`) and `MOORLINE_TESTENV_DIR` (default this folder)
are read too.
