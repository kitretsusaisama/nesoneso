-- Generated from database/migrations/2025_08_28_083657_create_add_ons_table.php
CREATE TABLE IF NOT EXISTS `add_ons` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `module` VARCHAR(255) NOT NULL,
    `name` VARCHAR(255) NOT NULL,
    `monthly_price` DECIMAL(8, 2) NOT NULL,
    `yearly_price` DECIMAL(8, 2) NOT NULL,
    `image` VARCHAR(255) NULL,
    `is_enable` TINYINT(1) NOT NULL DEFAULT 0,
    `for_admin` TINYINT(1) NOT NULL DEFAULT 0,
    `package_name` VARCHAR(255) NOT NULL,
    `priority` INT NOT NULL DEFAULT 0,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
