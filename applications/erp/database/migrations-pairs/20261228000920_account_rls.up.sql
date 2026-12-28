-- Account ledger and invoice tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE vendors ENABLE ROW LEVEL SECURITY;
ALTER TABLE vendors FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS vendors_tenant_isolation ON vendors;
CREATE POLICY vendors_tenant_isolation ON vendors
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE customers ENABLE ROW LEVEL SECURITY;
ALTER TABLE customers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS customers_tenant_isolation ON customers;
CREATE POLICY customers_tenant_isolation ON customers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE account_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE account_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS account_categories_tenant_isolation ON account_categories;
CREATE POLICY account_categories_tenant_isolation ON account_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE account_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE account_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS account_types_tenant_isolation ON account_types;
CREATE POLICY account_types_tenant_isolation ON account_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE chart_of_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE chart_of_accounts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS chart_of_accounts_tenant_isolation ON chart_of_accounts;
CREATE POLICY chart_of_accounts_tenant_isolation ON chart_of_accounts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE opening_balances ENABLE ROW LEVEL SECURITY;
ALTER TABLE opening_balances FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS opening_balances_tenant_isolation ON opening_balances;
CREATE POLICY opening_balances_tenant_isolation ON opening_balances
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE bank_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE bank_accounts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS bank_accounts_tenant_isolation ON bank_accounts;
CREATE POLICY bank_accounts_tenant_isolation ON bank_accounts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE journal_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE journal_entries FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS journal_entries_tenant_isolation ON journal_entries;
CREATE POLICY journal_entries_tenant_isolation ON journal_entries
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE journal_entry_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE journal_entry_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS journal_entry_items_tenant_isolation ON journal_entry_items;
CREATE POLICY journal_entry_items_tenant_isolation ON journal_entry_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE bank_transactions ENABLE ROW LEVEL SECURITY;
ALTER TABLE bank_transactions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS bank_transactions_tenant_isolation ON bank_transactions;
CREATE POLICY bank_transactions_tenant_isolation ON bank_transactions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE bank_transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE bank_transfers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS bank_transfers_tenant_isolation ON bank_transfers;
CREATE POLICY bank_transfers_tenant_isolation ON bank_transfers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE vendor_payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE vendor_payments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS vendor_payments_tenant_isolation ON vendor_payments;
CREATE POLICY vendor_payments_tenant_isolation ON vendor_payments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE customer_payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_payments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS customer_payments_tenant_isolation ON customer_payments;
CREATE POLICY customer_payments_tenant_isolation ON customer_payments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE debit_notes ENABLE ROW LEVEL SECURITY;
ALTER TABLE debit_notes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS debit_notes_tenant_isolation ON debit_notes;
CREATE POLICY debit_notes_tenant_isolation ON debit_notes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE credit_notes ENABLE ROW LEVEL SECURITY;
ALTER TABLE credit_notes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS credit_notes_tenant_isolation ON credit_notes;
CREATE POLICY credit_notes_tenant_isolation ON credit_notes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE revenues ENABLE ROW LEVEL SECURITY;
ALTER TABLE revenues FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS revenues_tenant_isolation ON revenues;
CREATE POLICY revenues_tenant_isolation ON revenues
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE expenses ENABLE ROW LEVEL SECURITY;
ALTER TABLE expenses FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS expenses_tenant_isolation ON expenses;
CREATE POLICY expenses_tenant_isolation ON expenses
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE revenue_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE revenue_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS revenue_categories_tenant_isolation ON revenue_categories;
CREATE POLICY revenue_categories_tenant_isolation ON revenue_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE expense_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE expense_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS expense_categories_tenant_isolation ON expense_categories;
CREATE POLICY expense_categories_tenant_isolation ON expense_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE debit_note_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE debit_note_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS debit_note_items_tenant_isolation ON debit_note_items;
CREATE POLICY debit_note_items_tenant_isolation ON debit_note_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE debit_note_applications ENABLE ROW LEVEL SECURITY;
ALTER TABLE debit_note_applications FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS debit_note_applications_tenant_isolation ON debit_note_applications;
CREATE POLICY debit_note_applications_tenant_isolation ON debit_note_applications
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE credit_note_applications ENABLE ROW LEVEL SECURITY;
ALTER TABLE credit_note_applications FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS credit_note_applications_tenant_isolation ON credit_note_applications;
CREATE POLICY credit_note_applications_tenant_isolation ON credit_note_applications
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE customer_payment_allocations ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_payment_allocations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS customer_payment_allocations_tenant_isolation ON customer_payment_allocations;
CREATE POLICY customer_payment_allocations_tenant_isolation ON customer_payment_allocations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE purchase_invoices ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_invoices FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_invoices_tenant_isolation ON purchase_invoices;
CREATE POLICY purchase_invoices_tenant_isolation ON purchase_invoices
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE purchase_returns ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_returns FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_returns_tenant_isolation ON purchase_returns;
CREATE POLICY purchase_returns_tenant_isolation ON purchase_returns
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sales_invoices ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoices FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoices_tenant_isolation ON sales_invoices;
CREATE POLICY sales_invoices_tenant_isolation ON sales_invoices
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sales_invoice_returns ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_returns FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_returns_tenant_isolation ON sales_invoice_returns;
CREATE POLICY sales_invoice_returns_tenant_isolation ON sales_invoice_returns
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE debit_note_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE debit_note_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS debit_note_item_taxes_tenant_isolation ON debit_note_item_taxes;
CREATE POLICY debit_note_item_taxes_tenant_isolation ON debit_note_item_taxes
    USING (EXISTS (SELECT 1 FROM debit_note_items i WHERE i.id = debit_note_item_taxes.item_id AND i.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM debit_note_items i WHERE i.id = debit_note_item_taxes.item_id AND i.created_by = erp_current_company_id()));

ALTER TABLE vendor_payment_allocations ENABLE ROW LEVEL SECURITY;
ALTER TABLE vendor_payment_allocations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS vendor_payment_allocations_tenant_isolation ON vendor_payment_allocations;
CREATE POLICY vendor_payment_allocations_tenant_isolation ON vendor_payment_allocations
    USING (EXISTS (SELECT 1 FROM vendor_payments p WHERE p.id = vendor_payment_allocations.payment_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM vendor_payments p WHERE p.id = vendor_payment_allocations.payment_id AND p.created_by = erp_current_company_id()));

ALTER TABLE credit_note_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE credit_note_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS credit_note_items_tenant_isolation ON credit_note_items;
CREATE POLICY credit_note_items_tenant_isolation ON credit_note_items
    USING (EXISTS (SELECT 1 FROM credit_notes n WHERE n.id = credit_note_items.credit_note_id AND n.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM credit_notes n WHERE n.id = credit_note_items.credit_note_id AND n.created_by = erp_current_company_id()));

ALTER TABLE credit_note_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE credit_note_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS credit_note_item_taxes_tenant_isolation ON credit_note_item_taxes;
CREATE POLICY credit_note_item_taxes_tenant_isolation ON credit_note_item_taxes
    USING (EXISTS (SELECT 1 FROM credit_note_items i JOIN credit_notes n ON n.id = i.credit_note_id WHERE i.id = credit_note_item_taxes.item_id AND n.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM credit_note_items i JOIN credit_notes n ON n.id = i.credit_note_id WHERE i.id = credit_note_item_taxes.item_id AND n.created_by = erp_current_company_id()));

ALTER TABLE purchase_invoice_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_invoice_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_invoice_items_tenant_isolation ON purchase_invoice_items;
CREATE POLICY purchase_invoice_items_tenant_isolation ON purchase_invoice_items
    USING (EXISTS (SELECT 1 FROM purchase_invoices p WHERE p.id = purchase_invoice_items.invoice_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_invoices p WHERE p.id = purchase_invoice_items.invoice_id AND p.created_by = erp_current_company_id()));

ALTER TABLE purchase_invoice_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_invoice_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_invoice_item_taxes_tenant_isolation ON purchase_invoice_item_taxes;
CREATE POLICY purchase_invoice_item_taxes_tenant_isolation ON purchase_invoice_item_taxes
    USING (EXISTS (SELECT 1 FROM purchase_invoice_items i JOIN purchase_invoices p ON p.id = i.invoice_id WHERE i.id = purchase_invoice_item_taxes.item_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_invoice_items i JOIN purchase_invoices p ON p.id = i.invoice_id WHERE i.id = purchase_invoice_item_taxes.item_id AND p.created_by = erp_current_company_id()));

ALTER TABLE purchase_return_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_items_tenant_isolation ON purchase_return_items;
CREATE POLICY purchase_return_items_tenant_isolation ON purchase_return_items
    USING (EXISTS (SELECT 1 FROM purchase_returns r WHERE r.id = purchase_return_items.return_id AND r.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_returns r WHERE r.id = purchase_return_items.return_id AND r.created_by = erp_current_company_id()));

ALTER TABLE purchase_return_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_item_taxes_tenant_isolation ON purchase_return_item_taxes;
CREATE POLICY purchase_return_item_taxes_tenant_isolation ON purchase_return_item_taxes
    USING (EXISTS (SELECT 1 FROM purchase_return_items i JOIN purchase_returns r ON r.id = i.return_id WHERE i.id = purchase_return_item_taxes.item_id AND r.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_return_items i JOIN purchase_returns r ON r.id = i.return_id WHERE i.id = purchase_return_item_taxes.item_id AND r.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_items_tenant_isolation ON sales_invoice_items;
CREATE POLICY sales_invoice_items_tenant_isolation ON sales_invoice_items
    USING (EXISTS (SELECT 1 FROM sales_invoices s WHERE s.id = sales_invoice_items.invoice_id AND s.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoices s WHERE s.id = sales_invoice_items.invoice_id AND s.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_item_taxes_tenant_isolation ON sales_invoice_item_taxes;
CREATE POLICY sales_invoice_item_taxes_tenant_isolation ON sales_invoice_item_taxes
    USING (EXISTS (SELECT 1 FROM sales_invoice_items i JOIN sales_invoices s ON s.id = i.invoice_id WHERE i.id = sales_invoice_item_taxes.item_id AND s.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoice_items i JOIN sales_invoices s ON s.id = i.invoice_id WHERE i.id = sales_invoice_item_taxes.item_id AND s.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_return_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_items_tenant_isolation ON sales_invoice_return_items;
CREATE POLICY sales_invoice_return_items_tenant_isolation ON sales_invoice_return_items
    USING (EXISTS (SELECT 1 FROM sales_invoice_returns r WHERE r.id = sales_invoice_return_items.return_id AND r.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoice_returns r WHERE r.id = sales_invoice_return_items.return_id AND r.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_return_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_item_taxes_tenant_isolation ON sales_invoice_return_item_taxes;
CREATE POLICY sales_invoice_return_item_taxes_tenant_isolation ON sales_invoice_return_item_taxes
    USING (EXISTS (SELECT 1 FROM sales_invoice_return_items i JOIN sales_invoice_returns r ON r.id = i.return_id WHERE i.id = sales_invoice_return_item_taxes.item_id AND r.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoice_return_items i JOIN sales_invoice_returns r ON r.id = i.return_id WHERE i.id = sales_invoice_return_item_taxes.item_id AND r.created_by = erp_current_company_id()));

