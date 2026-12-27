-- ProductService tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE product_service_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE product_service_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS product_service_categories_tenant_isolation ON product_service_categories;
CREATE POLICY product_service_categories_tenant_isolation ON product_service_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE product_service_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE product_service_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS product_service_taxes_tenant_isolation ON product_service_taxes;
CREATE POLICY product_service_taxes_tenant_isolation ON product_service_taxes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE product_service_units ENABLE ROW LEVEL SECURITY;
ALTER TABLE product_service_units FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS product_service_units_tenant_isolation ON product_service_units;
CREATE POLICY product_service_units_tenant_isolation ON product_service_units
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE product_service_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE product_service_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS product_service_items_tenant_isolation ON product_service_items;
CREATE POLICY product_service_items_tenant_isolation ON product_service_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE warehouse_stocks ENABLE ROW LEVEL SECURITY;
ALTER TABLE warehouse_stocks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warehouse_stocks_tenant_isolation ON warehouse_stocks;
CREATE POLICY warehouse_stocks_tenant_isolation ON warehouse_stocks
    USING (EXISTS (
        SELECT 1 FROM product_service_items i
        WHERE i.id = warehouse_stocks.product_id
          AND i.created_by = erp_current_company_id()
    ))
    WITH CHECK (EXISTS (
        SELECT 1 FROM product_service_items i
        WHERE i.id = warehouse_stocks.product_id
          AND i.created_by = erp_current_company_id()
    ));
