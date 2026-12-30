ALTER TABLE transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE transfers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS transfers_tenant_isolation ON transfers;
CREATE POLICY transfers_tenant_isolation ON transfers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE purchase_returns ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_returns FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_returns_tenant_isolation ON purchase_returns;
CREATE POLICY purchase_returns_tenant_isolation ON purchase_returns
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sales_invoice_returns ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_returns FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_returns_tenant_isolation ON sales_invoice_returns;
CREATE POLICY sales_invoice_returns_tenant_isolation ON sales_invoice_returns
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sales_proposals ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_proposals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposals_tenant_isolation ON sales_proposals;
CREATE POLICY sales_proposals_tenant_isolation ON sales_proposals
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE purchase_return_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_items_tenant_isolation ON purchase_return_items;
CREATE POLICY purchase_return_items_tenant_isolation ON purchase_return_items
    USING (EXISTS (SELECT 1 FROM purchase_returns p WHERE p.id = purchase_return_items.return_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_returns p WHERE p.id = purchase_return_items.return_id AND p.created_by = erp_current_company_id()));

ALTER TABLE purchase_return_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_return_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS purchase_return_item_taxes_tenant_isolation ON purchase_return_item_taxes;
CREATE POLICY purchase_return_item_taxes_tenant_isolation ON purchase_return_item_taxes
    USING (EXISTS (SELECT 1 FROM purchase_return_items i JOIN purchase_returns p ON p.id = i.return_id WHERE i.id = purchase_return_item_taxes.item_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM purchase_return_items i JOIN purchase_returns p ON p.id = i.return_id WHERE i.id = purchase_return_item_taxes.item_id AND p.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_return_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_items_tenant_isolation ON sales_invoice_return_items;
CREATE POLICY sales_invoice_return_items_tenant_isolation ON sales_invoice_return_items
    USING (EXISTS (SELECT 1 FROM sales_invoice_returns p WHERE p.id = sales_invoice_return_items.return_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoice_returns p WHERE p.id = sales_invoice_return_items.return_id AND p.created_by = erp_current_company_id()));

ALTER TABLE sales_invoice_return_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_invoice_return_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_invoice_return_item_taxes_tenant_isolation ON sales_invoice_return_item_taxes;
CREATE POLICY sales_invoice_return_item_taxes_tenant_isolation ON sales_invoice_return_item_taxes
    USING (EXISTS (SELECT 1 FROM sales_invoice_return_items i JOIN sales_invoice_returns p ON p.id = i.return_id WHERE i.id = sales_invoice_return_item_taxes.item_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_invoice_return_items i JOIN sales_invoice_returns p ON p.id = i.return_id WHERE i.id = sales_invoice_return_item_taxes.item_id AND p.created_by = erp_current_company_id()));

ALTER TABLE sales_proposal_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_proposal_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposal_items_tenant_isolation ON sales_proposal_items;
CREATE POLICY sales_proposal_items_tenant_isolation ON sales_proposal_items
    USING (EXISTS (SELECT 1 FROM sales_proposals p WHERE p.id = sales_proposal_items.proposal_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_proposals p WHERE p.id = sales_proposal_items.proposal_id AND p.created_by = erp_current_company_id()));

ALTER TABLE sales_proposal_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_proposal_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_proposal_item_taxes_tenant_isolation ON sales_proposal_item_taxes;
CREATE POLICY sales_proposal_item_taxes_tenant_isolation ON sales_proposal_item_taxes
    USING (EXISTS (SELECT 1 FROM sales_proposal_items i JOIN sales_proposals p ON p.id = i.proposal_id WHERE i.id = sales_proposal_item_taxes.item_id AND p.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_proposal_items i JOIN sales_proposals p ON p.id = i.proposal_id WHERE i.id = sales_proposal_item_taxes.item_id AND p.created_by = erp_current_company_id()));
