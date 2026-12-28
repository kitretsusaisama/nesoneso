-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_01_20_000004_create_newsletter_subscribers_table.php
CREATE TABLE IF NOT EXISTS newsletter_subscribers (
    id BIGSERIAL PRIMARY KEY,
    email VARCHAR(255) NOT NULL,
    subscribed_at TIMESTAMP(0) WITHOUT TIME ZONE NOT NULL,
    ip_address VARCHAR(255),
    country VARCHAR(255),
    city VARCHAR(255),
    region VARCHAR(255),
    country_code VARCHAR(2),
    isp VARCHAR(255),
    org VARCHAR(255),
    timezone VARCHAR(255),
    latitude NUMERIC(10, 8),
    longitude NUMERIC(11, 8),
    user_agent VARCHAR(255),
    browser VARCHAR(255),
    os VARCHAR(255),
    device VARCHAR(255),
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
CREATE INDEX IF NOT EXISTS newsletter_subscribers_subscribed_at_index ON newsletter_subscribers (subscribed_at);
CREATE UNIQUE INDEX IF NOT EXISTS newsletter_subscribers_email_unique ON newsletter_subscribers (email);
