-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_06_105850_create_payrolls_table.php
CREATE TABLE IF NOT EXISTS payrolls (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    payroll_frequency VARCHAR(255) NOT NULL DEFAULT 'monthly' CHECK (payroll_frequency IN ('weekly', 'biweekly', 'monthly')),
    pay_period_start DATE,
    pay_period_end DATE,
    pay_date DATE,
    notes TEXT,
    total_gross_pay NUMERIC(10, 2),
    total_deductions NUMERIC(10, 2),
    total_net_pay NUMERIC(10, 2),
    employee_count INTEGER,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'processing', 'completed', 'cancelled')),
    is_payroll_paid VARCHAR(255) NOT NULL DEFAULT 'unpaid' CHECK (is_payroll_paid IN ('paid', 'unpaid')),
    bank_account_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT payrolls_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES bank_accounts(id) ON DELETE SET NULL,
    CONSTRAINT payrolls_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT payrolls_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS payrolls_creator_id_index ON payrolls (creator_id);
CREATE INDEX IF NOT EXISTS payrolls_created_by_index ON payrolls (created_by);
