-- Eghil PostgreSQL role separation (11-SPEC §24, P6.1.2).
-- Migration owner ≠ platform runtime ≠ tenant runtime ≠ reporting.
-- Executed automatically by `docker/postgres-init/01-roles.sh` in dev/CI, and
-- run ONCE by operators in production as cluster bootstrap superuser:
--
--   psql "$EGHIL_BOOTSTRAP_URL" \
--     -v owner_password="$EGHIL_OWNER_PASSWORD" \
--     -v platform_password="$EGHIL_PLATFORM_PASSWORD" \
--     -v report_password="$EGHIL_REPORT_PASSWORD" \
--     -v trust_verifier_password="$EGHIL_TRUST_VERIFIER_PASSWORD" \
--     -v key_agent_password="$EGHIL_KEY_AGENT_PASSWORD" \
--     -f database/roles.sql
--
-- Passwords MUST be supplied via psql `-v` variables (never hardcoded here).
-- `eghil_trust_verifier` is a separate credential used only by KF20/KF23
-- grant issuance and attestation verification. `eghil_key_agent` is a separate
-- narrower credential used only by the mTLS key-agent daemon. Do not share
-- either credential with ordinary APIs or the general platform runtime.

-- Owns schema objects. The only role allowed to run migrations (`EGHIL_MIGRATIONS_URL`).
-- psql does not interpolate :'variables' inside dollar-quoted DO blocks, so
-- create missing roles with \gexec over format(... %L).
-- Re-running this bootstrap rotates the password of an existing role to the
-- supplied secret; CREATE only fills a missing role.
SELECT format('ALTER ROLE eghil_owner PASSWORD %L', :'owner_password')
WHERE EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_owner') \gexec

SELECT format(
  'CREATE ROLE eghil_owner LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE PASSWORD %L',
  :'owner_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_owner') \gexec

-- Long-lived platform-plane runtime (no DDL, NOBYPASSRLS, explicit policy arm).
SELECT format('ALTER ROLE eghil_platform PASSWORD %L', :'platform_password')
WHERE EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_platform') \gexec

SELECT format(
  'CREATE ROLE eghil_platform LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L',
  :'platform_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_platform') \gexec

-- KF20 verifier-plane runtime: isolated identity allowed to persist verified
-- attestation receipts and manage trust roots/challenges. It is not a member of
-- eghil_platform and has no BYPASSRLS or DDL capability.
SELECT format('ALTER ROLE eghil_trust_verifier PASSWORD %L', :'trust_verifier_password')
WHERE EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_trust_verifier') \gexec

SELECT format(
  'CREATE ROLE eghil_trust_verifier LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L',
  :'trust_verifier_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_trust_verifier') \gexec

-- KF23 key-agent runtime: reads only enrolled trust/activation state, consumes
-- pre-registered grants, and appends secret-free key-release audit events.
SELECT format('ALTER ROLE eghil_key_agent PASSWORD %L', :'key_agent_password')
WHERE EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_key_agent') \gexec

SELECT format(
  'CREATE ROLE eghil_key_agent LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L',
  :'key_agent_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_key_agent') \gexec
ALTER ROLE eghil_key_agent LOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
REVOKE eghil_platform, eghil_trust_verifier FROM eghil_key_agent;

-- Tenant-plane group role. It is deliberately NOLOGIN: every tenant gets a distinct
-- LOGIN principal `eghil_t_<uuid-without-dashes>` mapped in
-- `eghil_tenant_db_principals`; the GUC is only a consistency hint.
SELECT 'CREATE ROLE eghil_tenant NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS'
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_tenant') \gexec
ALTER ROLE eghil_tenant NOLOGIN;

-- Read-only reporting replica access (no writes, NOBYPASSRLS, no tenant leakage).
SELECT format('ALTER ROLE eghil_report PASSWORD %L', :'report_password')
WHERE EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_report') \gexec

SELECT format(
  'CREATE ROLE eghil_report LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L',
  :'report_password'
)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'eghil_report') \gexec

GRANT USAGE, CREATE ON SCHEMA public TO eghil_owner;
GRANT USAGE ON SCHEMA public TO eghil_platform, eghil_tenant, eghil_report, eghil_trust_verifier, eghil_key_agent;

-- Grant owner-produced objects to runtimes. Owner still owns; runtimes use.
-- Fail closed by default: new tables are platform-only until their tenant
-- identity/RLS contract has been reviewed and an explicit grant is added.
ALTER DEFAULT PRIVILEGES FOR ROLE eghil_owner REVOKE ALL ON TABLES FROM eghil_tenant;
ALTER DEFAULT PRIVILEGES FOR ROLE eghil_owner REVOKE ALL ON SEQUENCES FROM eghil_tenant;
ALTER DEFAULT PRIVILEGES FOR ROLE eghil_owner GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO eghil_platform;
ALTER DEFAULT PRIVILEGES FOR ROLE eghil_owner GRANT SELECT ON TABLES TO eghil_report;
ALTER DEFAULT PRIVILEGES FOR ROLE eghil_owner GRANT USAGE, SELECT ON SEQUENCES TO eghil_platform;

-- Runtime roles never own tables; they cannot escalate via ownership.
REASSIGN OWNED BY eghil_platform TO eghil_owner;
REASSIGN OWNED BY eghil_tenant TO eghil_owner;
