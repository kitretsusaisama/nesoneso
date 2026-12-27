-- Generated from packages/workdo/LandingPage/src/Database/Migrations/2025_01_20_000004_create_newsletter_subscribers_table.php
CREATE TABLE IF NOT EXISTS `newsletter_subscribers` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `email` VARCHAR(255) NOT NULL,
    `subscribed_at` TIMESTAMP NOT NULL,
    `ip_address` VARCHAR(255) NULL,
    `country` VARCHAR(255) NULL,
    `city` VARCHAR(255) NULL,
    `region` VARCHAR(255) NULL,
    `country_code` VARCHAR(2) NULL,
    `isp` VARCHAR(255) NULL,
    `org` VARCHAR(255) NULL,
    `timezone` VARCHAR(255) NULL,
    `latitude` DECIMAL(10, 8) NULL,
    `longitude` DECIMAL(11, 8) NULL,
    `user_agent` VARCHAR(255) NULL,
    `browser` VARCHAR(255) NULL,
    `os` VARCHAR(255) NULL,
    `device` VARCHAR(255) NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    UNIQUE KEY `newsletter_subscribers_email_unique` (`email`),
    KEY `newsletter_subscribers_subscribed_at_index` (`subscribed_at`)
);
