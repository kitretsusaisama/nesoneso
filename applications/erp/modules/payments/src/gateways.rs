pub const ON_OFF: &[&str] = &["on", "off"];
pub const SANDBOX_LIVE: &[&str] = &["sandbox", "live"];
pub const SANDBOX_PRODUCTION: &[&str] = &["sandbox", "production"];
pub const PAYTAB_REGIONS: &[&str] = &["GLOBAL", "EGY", "JOR", "OMN", "SAU", "ARE"];
pub const ZERO_ONE_TWO: &[&str] = &["0", "1", "2"];
pub const ZERO_ONE: &[&str] = &["0", "1"];

pub struct FieldSpec {
    pub key: &'static str,
    pub required_when_enabled: bool,
    pub allowed: &'static [&'static str],
}

pub struct GatewaySpec {
    pub slug: &'static str,
    pub name: &'static str,
    pub enabled_key: &'static str,
    pub perm_edit: &'static str,
    pub perm_manage: &'static str,
    pub fields: &'static [FieldSpec],
}

pub const fn f(key: &'static str, required_when_enabled: bool, allowed: &'static [&'static str]) -> FieldSpec {
    FieldSpec { key, required_when_enabled, allowed }
}

pub static GATEWAYS: &[GatewaySpec] = &[
    GatewaySpec {
        slug: "aamarpay", name: "Aamarpay", enabled_key: "aamarpay_enabled",
        perm_edit: "edit-aamarpay-settings", perm_manage: "manage-aamarpay-settings",
        fields: &[
            f("aamarpay_enabled", true, ON_OFF),
            f("aamarpay_store_id", true, &[]),
            f("aamarpay_signature_key", true, &[]),
            f("aamarpay_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "authorizenet", name: "AuthorizeNet", enabled_key: "authorizenet_enabled",
        perm_edit: "edit-authorizenet-settings", perm_manage: "manage-authorizenet-settings",
        fields: &[
            f("authorizenet_enabled", true, ON_OFF),
            f("authorizenet_merchant_login_id", true, &[]),
            f("authorizenet_merchant_transaction_key", true, &[]),
            f("authorizenet_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "benefit", name: "Benefit", enabled_key: "benefit_enabled",
        perm_edit: "edit-benefit-settings", perm_manage: "manage-benefit-settings",
        fields: &[
            f("benefit_enabled", true, ON_OFF),
            f("benefit_api_key", true, &[]),
            f("benefit_secret_key", true, &[]),
            f("benefit_processing_channel_id", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "cashfree", name: "Cashfree", enabled_key: "cashfree_enabled",
        perm_edit: "edit-cashfree-settings", perm_manage: "manage-cashfree-settings",
        fields: &[
            f("cashfree_enabled", true, ON_OFF),
            f("cashfree_key", true, &[]),
            f("cashfree_secret", true, &[]),
            f("cashfree_mode", true, SANDBOX_PRODUCTION),
        ],
    },
    GatewaySpec {
        slug: "cinetpay", name: "CinetPay", enabled_key: "cinetpay_enabled",
        perm_edit: "edit-cinetpay-settings", perm_manage: "manage-cinetpay-settings",
        fields: &[
            f("cinetpay_enabled", true, ON_OFF),
            f("cinetpay_api_key", true, &[]),
            f("cinetpay_site_id", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "coingate", name: "Coingate", enabled_key: "coingate_enabled",
        perm_edit: "edit-coingate-settings", perm_manage: "manage-coingate-settings",
        fields: &[
            f("coingate_enabled", true, ON_OFF),
            f("coingate_mode", true, SANDBOX_LIVE),
            f("coingate_auth_token", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "easebuzz", name: "Easebuzz", enabled_key: "easebuzz_enabled",
        perm_edit: "edit-easebuzz-settings", perm_manage: "manage-easebuzz-settings",
        fields: &[
            f("easebuzz_enabled", true, ON_OFF),
            f("easebuzz_merchant_key", true, &[]),
            f("easebuzz_salt_key", true, &[]),
            f("easebuzz_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "fedapay", name: "Fedapay", enabled_key: "fedapay_enabled",
        perm_edit: "edit-fedapay-settings", perm_manage: "manage-fedapay-settings",
        fields: &[
            f("fedapay_enabled", true, ON_OFF),
            f("fedapay_public_key", true, &[]),
            f("fedapay_secret_key", true, &[]),
            f("fedapay_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "flutterwave", name: "Flutterwave", enabled_key: "flutterwave_enabled",
        perm_edit: "edit-flutterwave-settings", perm_manage: "manage-flutterwave-settings",
        fields: &[
            f("flutterwave_enabled", true, ON_OFF),
            f("flutterwave_public_key", true, &[]),
            f("flutterwave_secret_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "iyzipay", name: "Iyzipay", enabled_key: "iyzipay_enabled",
        perm_edit: "edit-iyzipay-settings", perm_manage: "manage-iyzipay-settings",
        fields: &[
            f("iyzipay_enabled", true, ON_OFF),
            f("iyzipay_api_key", true, &[]),
            f("iyzipay_secret_key", true, &[]),
            f("iyzipay_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "khalti", name: "Khalti", enabled_key: "khalti_enabled",
        perm_edit: "edit-khalti-settings", perm_manage: "manage-khalti-settings",
        fields: &[
            f("khalti_enabled", true, ON_OFF),
            f("khalti_mode", true, SANDBOX_LIVE),
            f("khalti_secret_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "mercado", name: "Mercado", enabled_key: "mercado_enabled",
        perm_edit: "edit-mercado-settings", perm_manage: "manage-mercado-settings",
        fields: &[
            f("mercado_enabled", true, ON_OFF),
            f("mercado_mode", true, SANDBOX_LIVE),
            f("mercado_access_token", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "midtrans", name: "Midtrans", enabled_key: "midtrans_enabled",
        perm_edit: "edit-midtrans-settings", perm_manage: "manage-midtrans-settings",
        fields: &[
            f("midtrans_enabled", true, ON_OFF),
            f("midtrans_secret_key", true, &[]),
            f("midtrans_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "mollie", name: "Mollie", enabled_key: "mollie_enabled",
        perm_edit: "edit-mollie-settings", perm_manage: "manage-mollie-settings",
        fields: &[
            f("mollie_enabled", true, ON_OFF),
            f("mollie_api_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "ozow", name: "Ozow", enabled_key: "ozow_enabled",
        perm_edit: "edit-ozow-settings", perm_manage: "manage-ozow-settings",
        fields: &[
            f("ozow_enabled", true, ON_OFF),
            f("ozow_site_key", true, &[]),
            f("ozow_private_key", true, &[]),
            f("ozow_api_key", true, &[]),
            f("ozow_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "paiementpro", name: "PaiementPro", enabled_key: "paiementpro_enabled",
        perm_edit: "edit-paiement-pro-settings", perm_manage: "manage-paiement-pro-settings",
        fields: &[
            f("paiementpro_enabled", true, ON_OFF),
            f("paiementpro_merchant_id", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "payfast", name: "Payfast", enabled_key: "payfast_enabled",
        perm_edit: "edit-payfast-settings", perm_manage: "manage-payfast-settings",
        fields: &[
            f("payfast_enabled", true, ON_OFF),
            f("payfast_merchant_id", true, &[]),
            f("payfast_merchant_key", true, &[]),
            f("payfast_salt_passphrase", true, &[]),
            f("payfast_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "payhere", name: "PayHere", enabled_key: "payhere_enabled",
        perm_edit: "edit-payhere-settings", perm_manage: "manage-payhere-settings",
        fields: &[
            f("payhere_enabled", true, ON_OFF),
            f("payhere_merchant_id", true, &[]),
            f("payhere_merchant_secret", true, &[]),
            f("payhere_app_id", true, &[]),
            f("payhere_app_secret", true, &[]),
            f("payhere_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "paypal", name: "Paypal", enabled_key: "paypal_enabled",
        perm_edit: "edit-paypal-settings", perm_manage: "manage-paypal-settings",
        fields: &[
            f("paypal_enabled", true, ON_OFF),
            f("paypal_client_id", true, &[]),
            f("paypal_secret_key", true, &[]),
            f("paypal_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "paystack", name: "Paystack", enabled_key: "paystack_enabled",
        perm_edit: "edit-paystack-settings", perm_manage: "manage-paystack-settings",
        fields: &[
            f("paystack_enabled", true, ON_OFF),
            f("paystack_public_key", true, &[]),
            f("paystack_secret_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "paytab", name: "PayTab", enabled_key: "paytab_payment_is_on",
        perm_edit: "edit-paytab-settings", perm_manage: "manage-paytab-settings",
        fields: &[
            f("paytab_payment_is_on", true, ON_OFF),
            f("paytab_profile_id", true, &[]),
            f("paytab_server_key", true, &[]),
            f("paytab_region", true, PAYTAB_REGIONS),
        ],
    },
    GatewaySpec {
        slug: "paytr", name: "PayTR", enabled_key: "paytr_enabled",
        perm_edit: "edit-paytr-settings", perm_manage: "manage-paytr-settings",
        fields: &[
            f("paytr_enabled", true, ON_OFF),
            f("paytr_merchant_id", true, &[]),
            f("paytr_merchant_key", true, &[]),
            f("paytr_merchant_salt", true, &[]),
            f("paytr_mode", true, SANDBOX_LIVE),
        ],
    },
    GatewaySpec {
        slug: "razorpay", name: "Razorpay", enabled_key: "razorpay_enabled",
        perm_edit: "edit-razorpay-settings", perm_manage: "manage-razorpay-settings",
        fields: &[
            f("razorpay_enabled", true, ON_OFF),
            f("razorpay_public_key", true, &[]),
            f("razorpay_secret_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "stripe", name: "Stripe", enabled_key: "stripe_enabled",
        perm_edit: "edit-stripe-settings", perm_manage: "manage-stripe-settings",
        fields: &[
            f("stripe_enabled", true, ON_OFF),
            f("stripe_key", true, &[]),
            f("stripe_secret", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "tap", name: "Tap", enabled_key: "tap_enabled",
        perm_edit: "edit-tap-settings", perm_manage: "manage-tap-settings",
        fields: &[
            f("tap_enabled", true, ON_OFF),
            f("tap_secret_key", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "toyyibpay", name: "Toyyibpay", enabled_key: "toyyibpay_enabled",
        perm_edit: "edit-toyyibpay-settings", perm_manage: "manage-toyyibpay-settings",
        fields: &[
            f("toyyibpay_enabled", true, ON_OFF),
            f("toyyibpay_secret_key", true, &[]),
            f("toyyibpay_category_code", true, &[]),
            f("toyyibpay_mode", true, SANDBOX_LIVE),
            f("toyyibpay_payment_channel", true, ZERO_ONE_TWO),
            f("toyyibpay_charge_to_customer", true, ZERO_ONE),
        ],
    },
    GatewaySpec {
        slug: "xendit", name: "Xendit", enabled_key: "xendit_enabled",
        perm_edit: "edit-xendit-settings", perm_manage: "manage-xendit-settings",
        fields: &[
            f("xendit_enabled", true, ON_OFF),
            f("xendit_key", true, &[]),
            f("xendit_token", true, &[]),
        ],
    },
    GatewaySpec {
        slug: "yookassa", name: "YooKassa", enabled_key: "yookassa_enabled",
        perm_edit: "edit-yookassa-settings", perm_manage: "manage-yookassa-settings",
        fields: &[
            f("yookassa_enabled", true, ON_OFF),
            f("yookassa_shop_id", true, &[]),
            f("yookassa_secret_key", true, &[]),
        ],
    },
];

pub fn find(slug: &str) -> Option<&'static GatewaySpec> {
    GATEWAYS.iter().find(|g| g.slug.eq_ignore_ascii_case(slug))
}
