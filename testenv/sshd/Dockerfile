# One image for every testenv SSH server; TESTENV_ROLE (bastion, target-a, target-b) picks what
# the entrypoint sets up. Test-only: fixed keys, a known password and passwordless sudo.
FROM debian:trixie-slim@sha256:353279db7fe205451ab3aaf24621c31ce51c344b72fc8a1e9e8003dc03833747

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
        openssh-server openssh-client sudo bash fish tcsh \
        docker-cli docker-compose busybox-static \
        iproute2 procps util-linux coreutils gawk \
        curl netcat-openbsd ca-certificates \
 && rm -rf /var/lib/apt/lists/* /etc/ssh/ssh_host_*

# pam_loginuid needs CAP_AUDIT_CONTROL, which a container does not have: without this every
# login is refused after authentication.
RUN sed -i 's/^session\s\+required\s\+pam_loginuid\.so/session optional pam_loginuid.so/' /etc/pam.d/sshd

COPY keys/password keys/id_ed25519.pub keys/id_rsa.pub keys/id_ed25519_passphrase.pub keys/user_ca.pub /testenv/keys/
COPY keys/hostkeys /testenv/hostkeys
COPY sshd/sshd_config /etc/ssh/sshd_config
COPY sshd/bin/ /opt/testenv/bin/
RUN chmod 755 /opt/testenv/bin/* && /opt/testenv/bin/setup-image

EXPOSE 22
HEALTHCHECK --interval=30s --timeout=5s --start-period=120s --start-interval=1s \
    CMD ["/opt/testenv/bin/health"]
ENTRYPOINT ["/opt/testenv/bin/entrypoint"]
