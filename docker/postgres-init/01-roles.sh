#!/bin/sh
# dev-only: local/CI test role provisioning; production MUST supply secrets out-of-band.
set -eu

psql -v ON_ERROR_STOP=1 \
  --username "$POSTGRES_USER" \
  --dbname "$POSTGRES_DB" \
  -v owner_password="${EGHIL_OWNER_PASSWORD:-dev_owner_pw}" \
  -v platform_password="${EGHIL_PLATFORM_PASSWORD:-dev_platform_pw}" \
  -v report_password="${EGHIL_REPORT_PASSWORD:-dev_report_pw}" \
  -v trust_verifier_password="${EGHIL_TRUST_VERIFIER_PASSWORD:-dev_trust_verifier_pw}" \
  -v key_agent_password="${EGHIL_KEY_AGENT_PASSWORD:-dev_key_agent_pw}" \
  -f /etc/eghil/roles.sql

# dev-only: the compose superuser (`POSTGRES_USER`, `eghil` by default) is the
# account config/dev.toml connects as. Let it assume the separated roles so a
# local/CI checkout can exercise the owner, platform and tenant planes without
# provisioning three more URLs. Production provisions membership out of band
# and never reuses this account.
psql -v ON_ERROR_STOP=1 \
  --username "$POSTGRES_USER" \
  --dbname "$POSTGRES_DB" \
  -c "GRANT eghil_owner, eghil_platform, eghil_tenant TO eghil"

