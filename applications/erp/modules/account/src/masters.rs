use axum::Router;
use erp_core_platform::crud::{
    routes as crud_routes, AutoCode, CrudSpec, Field, FieldKind,
};
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static VENDORS: CrudSpec = CrudSpec {
    path: "/api/v1/account/vendors",
    table: "vendors",
    permission_base: "vendors",
    resource_type: "account.vendor",
    fields: &[
        f("user_id", OptInt),
        f("vendor_code", OptText { max: 255 }),
        f("company_name", Text { max: 255 }),
        f("contact_person_name", Text { max: 255 }),
        f("contact_person_email", OptEmail),
        f("contact_person_mobile", OptText { max: 255 }),
        f("tax_number", OptText { max: 255 }),
        f("payment_terms", OptText { max: 255 }),
        f("billing_address", Json),
        f("shipping_address", OptJson),
        f("same_as_billing", OptBool),
        f("notes", OptText { max: 100000 }),
    ],
    filterable: &["company_name", "vendor_code", "tax_number"],
    sortable: &["company_name", "vendor_code", "created_at", "id"],
    searchable: &["company_name", "vendor_code", "tax_number", "contact_person_name"],
    default_sort: "created_at",
    auto_code: Some(AutoCode {
        column: "vendor_code",
        prefix: "VEN-",
        width: 4,
    }),
};

static CUSTOMERS: CrudSpec = CrudSpec {
    path: "/api/v1/account/customers",
    table: "customers",
    permission_base: "customers",
    resource_type: "account.customer",
    fields: &[
        f("user_id", OptInt),
        f("customer_code", OptText { max: 255 }),
        f("company_name", Text { max: 255 }),
        f("contact_person_name", Text { max: 255 }),
        f("contact_person_email", Email),
        f("contact_person_mobile", OptText { max: 255 }),
        f("tax_number", OptText { max: 255 }),
        f("payment_terms", OptText { max: 255 }),
        f("billing_address", Json),
        f("shipping_address", OptJson),
        f("same_as_billing", OptBool),
        f("notes", OptText { max: 100000 }),
    ],
    filterable: &["company_name", "customer_code", "tax_number"],
    sortable: &["company_name", "customer_code", "created_at", "id"],
    searchable: &["company_name", "customer_code", "tax_number", "contact_person_name"],
    default_sort: "created_at",
    auto_code: Some(AutoCode {
        column: "customer_code",
        prefix: "CUST-",
        width: 4,
    }),
};

static ACCOUNT_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/account/account-categories",
    table: "account_categories",
    permission_base: "account-types",
    resource_type: "account.category",
    fields: &[
        f("name", Text { max: 255 }),
        f("code", Text { max: 255 }),
        f("type", Text { max: 50 }),
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
    ],
    filterable: &["type", "is_active"],
    sortable: &["name", "code", "created_at", "id"],
    searchable: &["name", "code"],
    default_sort: "created_at",
    auto_code: None,
};

static ACCOUNT_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/account/account-types",
    table: "account_types",
    permission_base: "account-types",
    resource_type: "account.type",
    fields: &[
        f("category_id", Int),
        f("name", Text { max: 100 }),
        f("code", Text { max: 100 }),
        f("normal_balance", Text { max: 20 }),
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
        f("is_system_type", OptBool),
    ],
    filterable: &["category_id", "normal_balance", "is_active"],
    sortable: &["name", "code", "created_at", "id"],
    searchable: &["name", "code"],
    default_sort: "created_at",
    auto_code: None,
};

static CHART_OF_ACCOUNTS: CrudSpec = CrudSpec {
    path: "/api/v1/account/chart-of-accounts",
    table: "chart_of_accounts",
    permission_base: "chart-of-accounts",
    resource_type: "account.chart-of-account",
    fields: &[
        f("account_code", Text { max: 255 }),
        f("account_name", Text { max: 255 }),
        f("account_type_id", Int),
        f("parent_account_id", OptInt),
        f("level", OptInt),
        f("normal_balance", Text { max: 20 }),
        f("opening_balance", OptFloat),
        f("current_balance", OptFloat),
        f("is_active", OptBool),
        f("is_system_account", OptBool),
        f("description", OptText { max: 2000 }),
    ],
    filterable: &["account_type_id", "normal_balance", "is_active", "parent_account_id"],
    sortable: &["account_code", "account_name", "created_at", "id"],
    searchable: &["account_code", "account_name"],
    default_sort: "account_code",
    auto_code: None,
};

static OPENING_BALANCES: CrudSpec = CrudSpec {
    path: "/api/v1/account/opening-balances",
    table: "opening_balances",
    permission_base: "chart-of-accounts",
    resource_type: "account.opening-balance",
    fields: &[
        f("account_id", Int),
        f("financial_year", Text { max: 50 }),
        f("opening_balance", Float),
        f("balance_type", Text { max: 20 }),
        f("effective_date", Date),
    ],
    filterable: &["account_id", "financial_year", "balance_type"],
    sortable: &["financial_year", "effective_date", "created_at", "id"],
    searchable: &["financial_year"],
    default_sort: "created_at",
    auto_code: None,
};

static BANK_ACCOUNTS: CrudSpec = CrudSpec {
    path: "/api/v1/account/bank-accounts",
    table: "bank_accounts",
    permission_base: "bank-accounts",
    resource_type: "account.bank-account",
    fields: &[
        f("account_number", Text { max: 255 }),
        f("account_name", Text { max: 100 }),
        f("bank_name", Text { max: 100 }),
        f("branch_name", OptText { max: 100 }),
        f("account_type", Text { max: 50 }),
        f("payment_gateway", OptText { max: 100 }),
        f("opening_balance", OptFloat),
        f("current_balance", OptFloat),
        f("iban", OptText { max: 34 }),
        f("swift_code", OptText { max: 11 }),
        f("routing_number", OptText { max: 20 }),
        f("is_active", OptBool),
        f("gl_account_id", OptInt),
    ],
    filterable: &["account_type", "is_active", "gl_account_id"],
    sortable: &["account_name", "bank_name", "account_number", "created_at", "id"],
    searchable: &["account_number", "account_name", "bank_name"],
    default_sort: "created_at",
    auto_code: None,
};

static REVENUE_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/account/revenue-categories",
    table: "revenue_categories",
    permission_base: "revenue-categories",
    resource_type: "account.revenue-category",
    fields: &[
        f("category_name", Text { max: 255 }),
        f("category_code", Text { max: 255 }),
        f("description", OptText { max: 255 }),
        f("is_active", BoolText),
        f("gl_account_id", OptInt),
    ],
    filterable: &["is_active", "gl_account_id"],
    sortable: &["category_name", "category_code", "created_at", "id"],
    searchable: &["category_name", "category_code"],
    default_sort: "created_at",
    auto_code: None,
};

static EXPENSE_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/account/expense-categories",
    table: "expense_categories",
    permission_base: "expense-categories",
    resource_type: "account.expense-category",
    fields: &[
        f("category_name", Text { max: 255 }),
        f("category_code", Text { max: 255 }),
        f("description", OptText { max: 255 }),
        f("is_active", BoolText),
        f("gl_account_id", OptInt),
    ],
    filterable: &["is_active", "gl_account_id"],
    sortable: &["category_name", "category_code", "created_at", "id"],
    searchable: &["category_name", "category_code"],
    default_sort: "created_at",
    auto_code: None,
};

pub fn routes() -> Router<ErpState> {
    Router::new()
        .merge(crud_routes(&VENDORS))
        .merge(crud_routes(&CUSTOMERS))
        .merge(crud_routes(&ACCOUNT_CATEGORIES))
        .merge(crud_routes(&ACCOUNT_TYPES))
        .merge(crud_routes(&CHART_OF_ACCOUNTS))
        .merge(crud_routes(&OPENING_BALANCES))
        .merge(crud_routes(&BANK_ACCOUNTS))
        .merge(crud_routes(&REVENUE_CATEGORIES))
        .merge(crud_routes(&EXPENSE_CATEGORIES))
}
