ALTER TABLE transfers NO FORCE ROW LEVEL SECURITY;
ALTER TABLE transfers DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS transfers_tenant_isolation ON transfers;

ALTER TABLE purchase_returns NO FORCE ROW LEVEL SECURITY;
ALTER TABLE purchase_returns DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_returns_tenant_isolation ON purchase_returns;

ALTER TABLE sales_invoice_returns NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_returns DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_returns_tenant_isolation ON sales_invoice_returns;

ALTER TABLE sales_proposals NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_proposals DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposals_tenant_isolation ON sales_proposals;

ALTER TABLE purchase_return_items NO FORCE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_items DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_items_tenant_isolation ON purchase_return_items;

ALTER TABLE purchase_return_item_taxes NO FORCE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_item_taxes DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_item_taxes_tenant_isolation ON purchase_return_item_taxes;

ALTER TABLE sales_invoice_return_items NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_items DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_items_tenant_isolation ON sales_invoice_return_items;

ALTER TABLE sales_invoice_return_item_taxes NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_item_taxes DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_item_taxes_tenant_isolation ON sales_invoice_return_item_taxes;

ALTER TABLE sales_proposal_items NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_proposal_items DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposal_items_tenant_isolation ON sales_proposal_items;

ALTER TABLE sales_proposal_item_taxes NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sales_proposal_item_taxes DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposal_item_taxes_tenant_isolation ON sales_proposal_item_taxes;
