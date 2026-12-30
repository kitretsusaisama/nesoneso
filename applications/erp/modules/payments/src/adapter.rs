use std::collections::HashMap;
use std::time::Duration;

use eghil_framework::AppError;
use reqwest::{Client, Method};
use serde_json::{json, Map, Value};

pub struct Ctx<'a> {
    pub slug: &'a str,
    pub settings: &'a HashMap<String, String>,
    pub order_id: &'a str,
    pub amount: f64,
    pub currency: &'a str,
    pub plan_name: &'a str,
    pub email: &'a str,
    pub user_name: &'a str,
    pub success_url: &'a str,
    pub cancel_url: &'a str,
    pub extra: &'a Map<String, Value>,
}

pub struct Initiated {
    pub payment_url: String,
    pub reference: String,
}

pub struct VerifyOutcome {
    pub paid: bool,
    pub reference: Option<String>,
    pub receipt: Option<String>,
}

pub fn is_mock(settings: &HashMap<String, String>) -> bool {
    if std::env::var("EGHIL_PAYMENTS_MOCK")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"))
        .unwrap_or(false)
    {
        return true;
    }
    settings.values().any(|v| {
        let l = v.trim().to_ascii_lowercase();
        l.starts_with("mock") || l.starts_with("test_") || l.starts_with("test-") || l == "test" || l == "mock"
    })
}

fn gw_err(slug: &str, msg: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("{slug} gateway: {msg}"))
}

fn s<'a>(ctx: &'a Ctx<'_>, key: &str) -> &'a str {
    ctx.settings.get(key).map(String::as_str).unwrap_or("")
}

fn extra_str(ctx: &Ctx<'_>, key: &str) -> String {
    ctx.extra
        .get(key)
        .map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default()
}

fn live(ctx: &Ctx<'_>, mode_key: &str) -> bool {
    matches!(s(ctx, mode_key), "live" | "production")
}

fn encode_form(pairs: &[(String, String)]) -> String {
    fn enc(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

fn pairs(items: &[(&str, String)]) -> Vec<(String, String)> {
    items.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

async fn send(
    method: Method,
    url: &str,
    headers: &[(&str, String)],
    body: Option<(String, String)>,
) -> Result<Value, AppError> {
    let client = Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| gw_err("http", e))?;
    let mut req = client.request(method.clone(), url);
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    if let Some((ct, data)) = body {
        req = req.header("content-type", ct).body(data);
    }
    let resp = req.send().await.map_err(|e| gw_err("http", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| gw_err("http", e))?;
    if !status.is_success() {
        return Err(gw_err("http", format!("status {status}: {text}")));
    }
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!({"raw": text})))
}

async fn get_json(url: &str, headers: &[(&str, String)]) -> Result<Value, AppError> {
    send(Method::GET, url, headers, None).await
}

async fn post_json(url: &str, headers: &[(&str, String)], body: &Value) -> Result<Value, AppError> {
    send(Method::POST, url, headers, Some(("application/json".into(), body.to_string()))).await
}

async fn post_form(url: &str, headers: &[(&str, String)], items: &[(&str, String)]) -> Result<Value, AppError> {
    send(Method::POST, url, headers, Some(("application/x-www-form-urlencoded".into(), encode_form(&pairs(items))))).await
}

fn find_str(v: &Value, pointer: &str) -> Option<String> {
    v.pointer(pointer).and_then(|x| match x {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn truthy_status(v: &str) -> bool {
    matches!(
        v.to_ascii_lowercase().as_str(),
        "paid" | "success" | "succeeded" | "completed" | "complete" | "captured" | "approved" | "settlement"
            | "received" | "confirmed" | "accepted" | "active" | "1" | "true" | "authorized"
    )
}

pub async fn initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    if is_mock(ctx.settings) {
        let reference = format!("MOCK-{}-{}", ctx.slug.to_ascii_uppercase(), ctx.order_id);
        return Ok(Initiated {
            payment_url: format!(
                "https://mock.payments.local/{}/{}/checkout?reference={}",
                ctx.slug, ctx.order_id, reference
            ),
            reference,
        });
    }
    match ctx.slug {
        "stripe" => stripe_initiate(ctx).await,
        "paypal" => paypal_initiate(ctx).await,
        "razorpay" => razorpay_initiate(ctx).await,
        "paystack" => paystack_initiate(ctx).await,
        "flutterwave" => flutterwave_initiate(ctx).await,
        "mollie" => mollie_initiate(ctx).await,
        "cashfree" => cashfree_initiate(ctx).await,
        "cinetpay" => cinetpay_initiate(ctx).await,
        "coingate" => coingate_initiate(ctx).await,
        "fedapay" => fedapay_initiate(ctx).await,
        "khalti" => khalti_initiate(ctx).await,
        "mercado" => mercado_initiate(ctx).await,
        "midtrans" => midtrans_initiate(ctx).await,
        "ozow" => ozow_initiate(ctx).await,
        "payfast" => payfast_initiate(ctx).await,
        "payhere" => payhere_initiate(ctx).await,
        "paytab" => paytab_initiate(ctx).await,
        "paytr" => paytr_initiate(ctx).await,
        "tap" => tap_initiate(ctx).await,
        "toyyibpay" => toyyibpay_initiate(ctx).await,
        "xendit" => xendit_initiate(ctx).await,
        "yookassa" => yookassa_initiate(ctx).await,
        "aamarpay" => aamarpay_initiate(ctx).await,
        "authorizenet" => authorizenet_initiate(ctx).await,
        "benefit" => benefit_initiate(ctx).await,
        "paiementpro" => paiementpro_initiate(ctx).await,
        "easebuzz" => easebuzz_initiate(ctx).await,
        "iyzipay" => iyzipay_initiate(ctx).await,
        other => Err(gw_err(other, "unsupported gateway")),
    }
}

fn minor_units(amount: f64, zero_decimal: &[&str], currency: &str) -> i64 {
    if zero_decimal.contains(&currency.to_ascii_uppercase().as_str()) {
        amount.round() as i64
    } else {
        (amount * 100.0).round() as i64
    }
}

async fn stripe_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let secret = s(ctx, "stripe_secret");
    let auth = vec![("Authorization", format!("Bearer {secret}"))];
    let amount = minor_units(ctx.amount, &["JPY", "KRW", "VND"], ctx.currency);
    let form = pairs(&[
        ("mode", "payment".into()),
        ("success_url", ctx.success_url.into()),
        ("cancel_url", ctx.cancel_url.into()),
        ("line_items[0][price_data][currency]", ctx.currency.to_string()),
        ("line_items[0][price_data][product_data][name]", ctx.plan_name.to_string()),
        ("line_items[0][price_data][unit_amount]", amount.to_string()),
        ("line_items[0][quantity]", "1".into()),
        ("metadata[order_id]", ctx.order_id.to_string()),
    ]);
    let data = send(Method::POST, "https://api.stripe.com/v1/checkout/sessions", &auth, Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let url = find_str(&data, "/url").ok_or_else(|| gw_err("stripe", format!("missing url: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn paypal_token(ctx: &Ctx<'_>) -> Result<String, AppError> {
    let base = if live(ctx, "paypal_mode") { "https://api-m.paypal.com" } else { "https://api-m.sandbox.paypal.com" };
    let auth_basic = format!("{}:{}", s(ctx, "paypal_client_id"), s(ctx, "paypal_secret_key"));
    let auth = vec![("Authorization", format!("Basic {}", base64_encode(auth_basic.as_bytes())))];
    let data = post_form(&format!("{base}/v1/oauth2/token"), &auth, &[("grant_type", "client_credentials".into())]).await?;
    find_str(&data, "/access_token").ok_or_else(|| gw_err("paypal", "missing access token"))
}

fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 { T[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(b[2] & 0x3f) as usize] as char } else { '=' });
    }
    out
}

async fn paypal_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "paypal_mode") { "https://api-m.paypal.com" } else { "https://api-m.sandbox.paypal.com" };
    let token = paypal_token(ctx).await?;
    let auth = vec![("Authorization", format!("Bearer {token}"))];
    let body = json!({
        "intent": "CAPTURE",
        "purchase_units": [{
            "reference_id": ctx.order_id,
            "description": ctx.plan_name,
            "amount": {"currency_code": ctx.currency, "value": format!("{:.2}", ctx.amount)}
        }],
        "application_context": {"return_url": ctx.success_url, "cancel_url": ctx.cancel_url, "user_action": "PAY_NOW"}
    });
    let data = post_json(&format!("{base}/v2/checkout/orders"), &auth, &body).await?;
    let id = find_str(&data, "/id").ok_or_else(|| gw_err("paypal", format!("missing order id: {data}")))?;
    let url = data["links"].as_array().and_then(|arr| arr.iter().find(|l| l["rel"] == "approve")).and_then(|l| l["href"].as_str().map(str::to_string))
        .ok_or_else(|| gw_err("paypal", "missing approve link"))?;
    Ok(Initiated { payment_url: url, reference: id })
}

async fn razorpay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let key = s(ctx, "razorpay_public_key");
    let auth = vec![("Authorization", format!("Basic {}", base64_encode(format!("{key}:{}", s(ctx, "razorpay_secret_key")).as_bytes())))];
    let amount = minor_units(ctx.amount, &["JPY"], ctx.currency);
    let body = json!({"amount": amount, "currency": ctx.currency, "receipt": ctx.order_id, "notes": {"plan": ctx.plan_name}});
    let data = post_json("https://api.razorpay.com/v1/orders", &auth, &body).await?;
    let id = find_str(&data, "/id").ok_or_else(|| gw_err("razorpay", format!("missing order id: {data}")))?;
    Ok(Initiated {
        payment_url: format!("https://checkout.razorpay.com/v1/checkout.html?order_id={id}&key_id={key}"),
        reference: id,
    })
}

async fn paystack_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let auth = vec![("Authorization", format!("Bearer {}", s(ctx, "paystack_secret_key")))];
    let amount = minor_units(ctx.amount, &["JPY"], ctx.currency);
    let body = json!({"email": ctx.email, "amount": amount, "currency": ctx.currency, "callback_url": ctx.success_url, "reference": ctx.order_id, "metadata": {"plan": ctx.plan_name}});
    let data = post_json("https://api.paystack.co/transaction/initialize", &auth, &body).await?;
    let url = find_str(&data, "/data/authorization_url").ok_or_else(|| gw_err("paystack", format!("missing authorization_url: {data}")))?;
    let reference = find_str(&data, "/data/reference").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference })
}

async fn flutterwave_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let auth = vec![("Authorization", format!("Bearer {}", s(ctx, "flutterwave_secret_key")))];
    let body = json!({
        "tx_ref": ctx.order_id,
        "amount": ctx.amount,
        "currency": ctx.currency,
        "redirect_url": ctx.success_url,
        "customer": {"email": ctx.email, "name": ctx.user_name},
        "customizations": {"title": ctx.plan_name}
    });
    let data = post_json("https://api.flutterwave.com/v3/payments", &auth, &body).await?;
    let url = find_str(&data, "/data/link").ok_or_else(|| gw_err("flutterwave", format!("missing payment link: {data}")))?;
    Ok(Initiated { payment_url: url, reference: ctx.order_id.to_string() })
}

async fn mollie_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let auth = vec![("Authorization", format!("Bearer {}", s(ctx, "mollie_api_key")))];
    let body = json!({
        "amount": {"currency": ctx.currency, "value": format!("{:.2}", ctx.amount)},
        "description": ctx.plan_name,
        "redirectUrl": ctx.success_url,
        "metadata": {"order_id": ctx.order_id}
    });
    let data = post_json("https://api.mollie.com/v2/payments", &auth, &body).await?;
    let id = find_str(&data, "/id").ok_or_else(|| gw_err("mollie", format!("missing payment id: {data}")))?;
    let url = find_str(&data, "/_links/checkout/href").ok_or_else(|| gw_err("mollie", format!("missing checkout link: {data}")))?;
    Ok(Initiated { payment_url: url, reference: id })
}

async fn cashfree_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "cashfree_mode") { "https://api.cashfree.com" } else { "https://sandbox.cashfree.com" };
    let headers = vec![
        ("x-client-id", s(ctx, "cashfree_key").to_string()),
        ("x-client-secret", s(ctx, "cashfree_secret").to_string()),
        ("x-api-version", "2023-08-01".to_string()),
    ];
    let body = json!({
        "link_id": ctx.order_id,
        "link_amount": ctx.amount,
        "link_currency": ctx.currency,
        "link_purpose": ctx.plan_name,
        "customer_details": {"customer_id": ctx.email, "customer_email": ctx.email, "customer_phone": "9999999999"},
        "link_meta": {"return_url": ctx.success_url}
    });
    let data = post_json(&format!("{base}/pg/links"), &headers, &body).await?;
    let url = find_str(&data, "/link_url").ok_or_else(|| gw_err("cashfree", format!("missing link_url: {data}")))?;
    let reference = find_str(&data, "/link_id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference })
}

async fn cinetpay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let body = json!({
        "apikey": s(ctx, "cinetpay_api_key"),
        "site_id": s(ctx, "cinetpay_site_id"),
        "transaction_id": ctx.order_id,
        "amount": ctx.amount.round() as i64,
        "currency": ctx.currency,
        "description": ctx.plan_name,
        "return_url": ctx.success_url,
        "notify_url": ctx.success_url,
        "channels": "ALL"
    });
    let data = post_json("https://api-checkout.cinetpay.com/v2/payment", &[], &body).await?;
    let url = find_str(&data, "/data/payment_url").ok_or_else(|| gw_err("cinetpay", format!("missing payment_url: {data}")))?;
    Ok(Initiated { payment_url: url, reference: ctx.order_id.to_string() })
}

async fn coingate_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "coingate_mode") { "https://api.coingate.com/v2" } else { "https://api-sandbox.coingate.com/v2" };
    let headers = vec![("Authorization", format!("Token {}", s(ctx, "coingate_auth_token")))];
    let form = pairs(&[
        ("price_amount", format!("{:.2}", ctx.amount)),
        ("price_currency", ctx.currency.to_string()),
        ("receive_currency", "USDT".into()),
        ("title", ctx.plan_name.to_string()),
        ("description", ctx.order_id.to_string()),
        ("callback_url", ctx.success_url.to_string()),
        ("success_url", ctx.success_url.to_string()),
        ("cancel_url", ctx.cancel_url.to_string()),
    ]);
    let data = send(Method::POST, &format!("{base}/orders"), &headers, Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let url = find_str(&data, "/payment_url").ok_or_else(|| gw_err("coingate", format!("missing payment_url: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn fedapay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "fedapay_mode") { "https://api.fedapay.com/v1" } else { "https://sandbox-api.fedapay.com/v1" };
    let headers = vec![("Authorization", format!("Bearer {}", s(ctx, "fedapay_secret_key")))];
    let body = json!({
        "description": ctx.plan_name,
        "amount": (ctx.amount * 100.0).round() as i64,
        "currency": {"iso": ctx.currency.to_ascii_uppercase()},
        "callback_url": ctx.success_url,
        "cancel_url": ctx.cancel_url,
        "customer": {"email": ctx.email, "firstname": ctx.user_name, "lastname": "Customer"}
    });
    let data = post_json(&format!("{base}/transactions"), &headers, &body).await?;
    let tx = &data["v1/transaction"];
    let url = tx["payment_url"].as_str().ok_or_else(|| gw_err("fedapay", format!("missing payment_url: {data}")))?.to_string();
    let reference = tx["reference"].as_str().or_else(|| tx["id"].as_str()).unwrap_or(ctx.order_id).to_string();
    Ok(Initiated { payment_url: url, reference })
}

async fn khalti_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "khalti_mode") { "https://khalti.com/api/v2" } else { "https://dev.khalti.com/api/v2" };
    let headers = vec![("Authorization", format!("Key {}", s(ctx, "khalti_secret_key")))];
    let body = json!({
        "return_url": ctx.success_url,
        "website_url": ctx.success_url,
        "amount": minor_units(ctx.amount, &["JPY"], ctx.currency),
        "purchase_order_id": ctx.order_id,
        "purchase_order_name": ctx.plan_name
    });
    let data = post_json(&format!("{base}/epayment/initiate/"), &headers, &body).await?;
    let url = find_str(&data, "/payment_url").ok_or_else(|| gw_err("khalti", format!("missing payment_url: {data}")))?;
    let reference = find_str(&data, "/pidx").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference })
}

async fn mercado_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let headers = vec![("Authorization", format!("Bearer {}", s(ctx, "mercado_access_token")))];
    let body = json!({
        "items": [{"title": ctx.plan_name, "quantity": 1, "currency_id": ctx.currency, "unit_price": ctx.amount}],
        "payer": {"email": ctx.email, "name": ctx.user_name},
        "back_urls": {"success": ctx.success_url, "failure": ctx.cancel_url, "pending": ctx.success_url},
        "auto_return": "approved",
        "external_reference": ctx.order_id
    });
    let data = post_json("https://api.mercadopago.com/checkout/preferences", &headers, &body).await?;
    let url = find_str(&data, "/init_point").or_else(|| find_str(&data, "/sandbox_init_point")).ok_or_else(|| gw_err("mercado", format!("missing init_point: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn midtrans_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "midtrans_mode") { "https://app.midtrans.com" } else { "https://app.sandbox.midtrans.com" };
    let headers = vec![("Authorization", format!("Basic {}", base64_encode(format!("{}:", s(ctx, "midtrans_secret_key")).as_bytes())))];
    let body = json!({
        "transaction_details": {"order_id": ctx.order_id, "gross_amount": ctx.amount},
        "customer_details": {"first_name": ctx.user_name, "email": ctx.email},
        "callbacks": {"finish": ctx.success_url}
    });
    let data = post_json(&format!("{base}/snap/v1/transactions"), &headers, &body).await?;
    let url = find_str(&data, "/redirect_url").ok_or_else(|| gw_err("midtrans", format!("missing redirect_url: {data}")))?;
    let reference = find_str(&data, "/token").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference })
}

async fn ozow_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let headers = vec![("ApiKey", s(ctx, "ozow_api_key").to_string())];
    let body = json!({
        "siteCode": s(ctx, "ozow_site_key"),
        "countryCode": "ZA",
        "currencyCode": ctx.currency,
        "amount": format!("{:.2}", ctx.amount),
        "transactionReference": ctx.order_id,
        "bankReference": ctx.plan_name,
        "cancelUrl": ctx.cancel_url,
        "errorUrl": ctx.cancel_url,
        "successUrl": ctx.success_url,
        "notifyUrl": ctx.success_url,
        "isTest": !live(ctx, "ozow_mode")
    });
    let data = post_json("https://api.ozow.com/postpaymentrequest", &headers, &body).await?;
    let url = find_str(&data, "/url").ok_or_else(|| gw_err("ozow", format!("missing url: {data}")))?;
    Ok(Initiated { payment_url: url, reference: ctx.order_id.to_string() })
}

async fn payfast_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "payfast_mode") { "https://www.payfast.co.za" } else { "https://sandbox.payfast.co.za" };
    let fields = pairs(&[
        ("merchant_id", s(ctx, "payfast_merchant_id").to_string()),
        ("merchant_key", s(ctx, "payfast_merchant_key").to_string()),
        ("return_url", ctx.success_url.to_string()),
        ("cancel_url", ctx.cancel_url.to_string()),
        ("notify_url", ctx.success_url.to_string()),
        ("name_first", split_name(ctx.user_name).0),
        ("name_last", split_name(ctx.user_name).1),
        ("email_address", ctx.email.to_string()),
        ("m_payment_id", ctx.order_id.to_string()),
        ("amount", format!("{:.2}", ctx.amount)),
        ("item_name", ctx.plan_name.to_string()),
    ]);
    let mut encoded = encode_form(&fields);
    let pass = s(ctx, "payfast_salt_passphrase");
    if !pass.is_empty() {
        encoded.push_str("&passphrase=");
        encoded.push_str(&encode_form(&[("p".into(), pass.to_string())])[2..]);
    }
    let sig = md5_hex(encoded.as_bytes());
    Ok(Initiated {
        payment_url: format!("{base}/eng/process?{encoded}&signature={sig}"),
        reference: ctx.order_id.to_string(),
    })
}

fn split_name(name: &str) -> (String, String) {
    let mut parts = name.split_whitespace();
    let first = parts.next().unwrap_or("Customer").to_string();
    let last = parts.next().unwrap_or("User").to_string();
    (first, last)
}

fn md5_hex(input: &[u8]) -> String {
    use md5::{Digest, Md5};
    let digest = Md5::digest(input);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = Sha256::digest(key);
        k[..32].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let out = outer.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn payhere_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "payhere_mode") { "https://www.payhere.lk" } else { "https://sandbox.payhere.lk" };
    Ok(Initiated {
        payment_url: format!(
            "{base}/pay/checkout?merchant_id={}&order_id={}&amount={:.2}&currency={}&return_url={}",
            s(ctx, "payhere_merchant_id"),
            ctx.order_id,
            ctx.amount,
            ctx.currency,
            ctx.success_url
        ),
        reference: ctx.order_id.to_string(),
    })
}

async fn paytab_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let body = json!({
        "profile_id": s(ctx, "paytab_profile_id"),
        "tran_type": "sale",
        "tran_class": "ecom",
        "cart_id": ctx.order_id,
        "cart_description": ctx.plan_name,
        "cart_currency": ctx.currency,
        "cart_amount": ctx.amount,
        "customer_details": {"name": ctx.user_name, "email": ctx.email},
        "callback": ctx.success_url,
        "return": ctx.success_url
    });
    let data = post_json("https://secure.paytabs.com/payment/request", &[("Authorization", format!("Bearer {}", s(ctx, "paytab_server_key")))], &body).await?;
    let url = find_str(&data, "/redirect_url").ok_or_else(|| gw_err("paytab", format!("missing redirect_url: {data}")))?;
    let reference = find_str(&data, "/tran_ref").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference })
}

async fn paytr_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let merchant_id = s(ctx, "paytr_merchant_id");
    let merchant_key = s(ctx, "paytr_merchant_key");
    let salt = s(ctx, "paytr_merchant_salt");
    let payment_amount = (ctx.amount * 100.0).round() as i64;
    let test_mode = if live(ctx, "paytr_mode") { "0" } else { "1" };
    let hash_str = format!(
        "{merchant_id}127.0.0.1{}{}{}{}{}{}{}{}",
        ctx.order_id, ctx.email, payment_amount, "", 0, 0, if ctx.currency.is_empty() { "TL" } else { ctx.currency }, test_mode
    );
    let paytr_token = base64_encode(&hmac_sha256(merchant_key.as_bytes(), format!("{hash_str}{salt}").as_bytes()));
    let form = pairs(&[
        ("merchant_id", merchant_id.to_string()),
        ("user_ip", "127.0.0.1".into()),
        ("merchant_oid", ctx.order_id.to_string()),
        ("email", ctx.email.to_string()),
        ("payment_type", "card".into()),
        ("payment_amount", payment_amount.to_string()),
        ("currency", if ctx.currency.is_empty() { "TL".into() } else { ctx.currency.to_string() }),
        ("test_mode", test_mode.to_string()),
        ("no_installment", "0".into()),
        ("max_installment", "0".into()),
        ("paytr_token", paytr_token),
        ("debug_on", "0".into()),
    ]);
    let data = send(Method::POST, "https://www.paytr.com/odeme/api/get-token", &[], Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let token = find_str(&data, "/token").ok_or_else(|| gw_err("paytr", format!("missing token: {data}")))?;
    Ok(Initiated { payment_url: format!("https://www.paytr.com/odeme/guvenli/{token}"), reference: ctx.order_id.to_string() })
}

async fn tap_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let headers = vec![("Authorization", format!("Bearer {}", s(ctx, "tap_secret_key")))];
    let body = json!({
        "amount": ctx.amount,
        "currency": ctx.currency,
        "customer": {"first_name": ctx.user_name, "email": ctx.email},
        "source": {"id": "src_all"},
        "redirect": {"url": ctx.success_url},
        "reference": {"order": ctx.order_id}
    });
    let data = post_json("https://api.tap.company/v2/charges", &headers, &body).await?;
    let url = find_str(&data, "/transaction/url").ok_or_else(|| gw_err("tap", format!("missing redirect url: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn toyyibpay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "toyyibpay_mode") { "https://toyyibpay.com" } else { "https://dev.toyyibpay.com" };
    let form = pairs(&[
        ("userSecretKey", s(ctx, "toyyibpay_secret_key").to_string()),
        ("categoryCode", s(ctx, "toyyibpay_category_code").to_string()),
        ("billName", ctx.plan_name.chars().take(30).collect()),
        ("billDescription", ctx.order_id.to_string()),
        ("billPriceSetting", "1".into()),
        ("billPayorInfo", "1".into()),
        ("billAmount", ((ctx.amount * 100.0).round() as i64).to_string()),
        ("billReturnUrl", ctx.success_url.to_string()),
        ("billCallbackUrl", ctx.success_url.to_string()),
        ("billExternalReferenceNo", ctx.order_id.to_string()),
        ("billTo", ctx.user_name.to_string()),
        ("billEmail", ctx.email.to_string()),
        ("billPhone", "0123456789".into()),
        ("billSplitPayment", "0".into()),
        ("billPaymentChannel", s(ctx, "toyyibpay_payment_channel").to_string()),
        ("billChargeToCustomer", s(ctx, "toyyibpay_charge_to_customer").to_string()),
    ]);
    let data = send(Method::POST, &format!("{base}/index.php/api/createBill"), &[], Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let code = data.as_array().and_then(|a| a.first()).and_then(|b| b["BillCode"].as_str()).map(str::to_string)
        .or_else(|| find_str(&data, "/BillCode")).ok_or_else(|| gw_err("toyyibpay", format!("missing BillCode: {data}")))?;
    Ok(Initiated { payment_url: format!("{base}/{code}"), reference: code })
}

async fn xendit_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let headers = vec![("Authorization", format!("Basic {}", base64_encode(format!("{}:", s(ctx, "xendit_key")).as_bytes())))];
    let body = json!({
        "external_id": ctx.order_id,
        "amount": ctx.amount,
        "currency": ctx.currency,
        "description": ctx.plan_name,
        "customer": {"email": ctx.email, "given_names": ctx.user_name},
        "success_redirect_url": ctx.success_url,
        "failure_redirect_url": ctx.cancel_url,
        "items": [{"name": ctx.plan_name, "quantity": 1, "price": ctx.amount}]
    });
    let data = post_json("https://api.xendit.co/v2/invoices", &headers, &body).await?;
    let url = find_str(&data, "/invoice_url").ok_or_else(|| gw_err("xendit", format!("missing invoice_url: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn yookassa_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let shop = s(ctx, "yookassa_shop_id");
    let secret = s(ctx, "yookassa_secret_key");
    let headers = vec![("Authorization", format!("Basic {}", base64_encode(format!("{shop}:{secret}").as_bytes()))), ("Idempotence-Key", ctx.order_id.to_string())];
    let body = json!({
        "amount": {"value": format!("{:.2}", ctx.amount), "currency": ctx.currency},
        "capture": true,
        "confirmation": {"type": "redirect", "return_url": ctx.success_url},
        "description": ctx.plan_name
    });
    let data = post_json("https://api.yookassa.ru/v3/payments", &headers, &body).await?;
    let url = find_str(&data, "/confirmation/confirmation_url").ok_or_else(|| gw_err("yookassa", format!("missing confirmation_url: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn aamarpay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let sandbox = !live(ctx, "aamarpay_mode");
    let request_url = if sandbox { "https://sandbox.aamarpay.com/request.php" } else { "https://secure.aamarpay.com/request.php" };
    let redirect = if sandbox { "https://sandbox.aamarpay.com/" } else { "https://secure.aamarpay.com/" };
    let form = pairs(&[
        ("store_id", s(ctx, "aamarpay_store_id").to_string()),
        ("amount", format!("{:.2}", ctx.amount)),
        ("currency", ctx.currency.to_string()),
        ("tran_id", ctx.order_id.to_string()),
        ("cus_name", ctx.user_name.to_string()),
        ("cus_email", ctx.email.to_string()),
        ("cus_phone", "1234567890".into()),
        ("success_url", ctx.success_url.to_string()),
        ("fail_url", ctx.cancel_url.to_string()),
        ("cancel_url", ctx.cancel_url.to_string()),
        ("signature_key", s(ctx, "aamarpay_signature_key").to_string()),
        ("desc", ctx.plan_name.to_string()),
    ]);
    let data = send(Method::POST, request_url, &[], Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let url = find_str(&data, "/payment_url").or_else(|| find_str(&data, "/raw").map(|r| format!("{redirect}{}", r.trim_matches('"')))).ok_or_else(|| gw_err("aamarpay", format!("missing payment_url: {data}")))?;
    Ok(Initiated { payment_url: url, reference: ctx.order_id.to_string() })
}

async fn authorizenet_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "authorizenet_mode") { "https://api.authorize.net/xml/v1/request.api" } else { "https://apitest.authorize.net/xml/v1/request.api" };
    let card = extra_str(ctx, "card_number");
    let exp = extra_str(ctx, "expiration_date");
    let cvv = extra_str(ctx, "cvv");
    if card.is_empty() || exp.is_empty() || cvv.is_empty() {
        return Err(AppError::validation("card_number, expiration_date, and cvv are required for AuthorizeNet"));
    }
    let body = json!({"createTransactionRequest": {
        "merchantAuthentication": {"name": s(ctx, "authorizenet_merchant_login_id"), "transactionKey": s(ctx, "authorizenet_merchant_transaction_key")},
        "refId": ctx.order_id,
        "transactionRequest": {
            "transactionType": "authCaptureTransaction",
            "amount": format!("{:.2}", ctx.amount),
            "payment": {"creditCard": {"cardNumber": card, "expirationDate": exp, "cardCode": cvv}},
            "order": {"invoiceNumber": ctx.order_id, "description": ctx.plan_name}
        }
    }});
    let data = post_json(base, &[], &body).await?;
    if find_str(&data, "/messages/resultCode").as_deref() == Some("Error") {
        return Err(gw_err("authorizenet", format!("transaction error: {data}")));
    }
    if find_str(&data, "/transactionResponse/responseCode").as_deref() != Some("1") {
        return Err(gw_err("authorizenet", format!("transaction not approved: {data}")));
    }
    let tx_id = find_str(&data, "/transactionResponse/transId").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: ctx.success_url.to_string(), reference: tx_id })
}

async fn benefit_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let headers = vec![("Authorization", format!("Bearer {}", s(ctx, "benefit_secret_key")))];
    let body = json!({
        "amount": (ctx.amount * 100.0).round() as i64,
        "currency": ctx.currency,
        "reference": ctx.order_id,
        "description": ctx.plan_name,
        "processing_channel_id": s(ctx, "benefit_processing_channel_id"),
        "customer": {"name": ctx.user_name, "email": ctx.email},
        "return_url": ctx.success_url
    });
    let data = post_json("https://api.sandbox.checkout.com/payment-links", &headers, &body).await?;
    let url = find_str(&data, "/_links/redirect/href").ok_or_else(|| gw_err("benefit", format!("missing redirect link: {data}")))?;
    let id = find_str(&data, "/id").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: id })
}

async fn paiementpro_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let body = json!({
        "merchantId": s(ctx, "paiementpro_merchant_id"),
        "amount": ctx.amount.round() as i64,
        "description": ctx.plan_name,
        "channel": ctx.extra.get("channel").and_then(Value::as_str).unwrap_or(""),
        "countryCurrencyCode": ctx.currency,
        "referenceNumber": ctx.order_id,
        "customerEmail": ctx.email,
        "customerFirstName": split_name(ctx.user_name).0,
        "customerLastname": split_name(ctx.user_name).1,
        "customerPhoneNumber": extra_str(ctx, "mobile_number"),
        "notificationURL": ctx.success_url,
        "returnURL": ctx.success_url
    });
    let data = post_json("https://www.paiementpro.net/webservice/onlinepayment/init/curl-init.php", &[], &body).await?;
    let url = find_str(&data, "/url").ok_or_else(|| gw_err("paiementpro", format!("missing url: {data}")))?;
    Ok(Initiated { payment_url: url, reference: ctx.order_id.to_string() })
}

async fn easebuzz_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    use sha2::{Digest, Sha512};
    let base = if live(ctx, "easebuzz_mode") { "https://pay.easebuzz.in/" } else { "https://testpay.easebuzz.in/" };
    let txnid = ctx.order_id;
    let amount = format!("{:.2}", ctx.amount);
    let productinfo = ctx.plan_name;
    let firstname = split_name(ctx.user_name).0;
    let email = ctx.email;
    let mut hash_input = format!("{}|{txnid}|{amount}|{productinfo}|{firstname}|{email}", s(ctx, "easebuzz_merchant_key"));
    hash_input.push_str("||||||||||");
    hash_input.push_str(s(ctx, "easebuzz_salt_key"));
    let hash = Sha512::digest(hash_input.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let form = pairs(&[
        ("key", s(ctx, "easebuzz_merchant_key").to_string()),
        ("txnid", txnid.to_string()),
        ("amount", amount),
        ("productinfo", productinfo.to_string()),
        ("firstname", firstname),
        ("email", email.to_string()),
        ("phone", extra_str(ctx, "easebuzz_mobile")),
        ("surl", ctx.success_url.to_string()),
        ("furl", ctx.cancel_url.to_string()),
        ("hash", hash),
    ]);
    let data = send(Method::POST, &format!("{base}payment/initiateLink"), &[], Some(("application/x-www-form-urlencoded".into(), encode_form(&form)))).await?;
    let access_key = find_str(&data, "/data").ok_or_else(|| gw_err("easebuzz", format!("missing access key: {data}")))?;
    Ok(Initiated { payment_url: format!("{base}pay/{access_key}"), reference: txnid.to_string() })
}

fn iyzipay_headers(ctx: &Ctx<'_>, uri: &str, body: &Value) -> Vec<(&'static str, String)> {
    let random = ctx.order_id;
    let payload = body.to_string();
    let sig_input = format!("{random}{uri}{payload}");
    let sig = hex(&hmac_sha256(s(ctx, "iyzipay_secret_key").as_bytes(), sig_input.as_bytes()));
    let auth_content = base64_encode(
        format!(
            "apiKey:{}&randomKey:{}&signature:{}",
            s(ctx, "iyzipay_api_key"),
            random,
            sig
        )
        .as_bytes(),
    );
    vec![
        ("Authorization", format!("IYZWSv2 {auth_content}")),
        ("x-iyzi-rnd", random.to_string()),
    ]
}

async fn iyzipay_initiate(ctx: &Ctx<'_>) -> Result<Initiated, AppError> {
    let base = if live(ctx, "iyzipay_mode") { "https://api.iyzipay.com" } else { "https://sandbox-api.iyzipay.com" };
    let uri = "/payment/iyzipos/checkoutform/initialize/auth/ecom";
    let (first, last) = split_name(ctx.user_name);
    let price = format!("{:.2}", ctx.amount);
    let body = json!({
        "locale": "en",
        "conversationId": ctx.order_id,
        "price": price,
        "paidPrice": price,
        "currency": ctx.currency,
        "callbackUrl": ctx.success_url,
        "enabledInstallments": [1],
        "paymentGroup": "PRODUCT",
        "buyer": {
            "id": ctx.order_id, "name": first, "surname": last, "email": ctx.email,
            "identityNumber": "11111111111", "registrationAddress": "Default Address",
            "ip": "127.0.0.1", "city": "Istanbul", "country": "Turkey", "zipCode": "34000"
        },
        "shippingAddress": {"contactName": ctx.user_name, "city": "Istanbul", "country": "Turkey", "address": "Default Address", "zipCode": "34000"},
        "billingAddress": {"contactName": ctx.user_name, "city": "Istanbul", "country": "Turkey", "address": "Default Address", "zipCode": "34000"},
        "basketItems": [{"id": "BI101", "name": ctx.plan_name, "category1": "Product", "category2": "Payment", "itemType": "PHYSICAL", "price": price}]
    });
    let headers = iyzipay_headers(ctx, uri, &body);
    let data = post_json(&format!("{base}{uri}"), &headers, &body).await?;
    let url = find_str(&data, "/paymentPageUrl").ok_or_else(|| gw_err("iyzipay", format!("missing paymentPageUrl: {data}")))?;
    let token = find_str(&data, "/token").unwrap_or_else(|| ctx.order_id.to_string());
    Ok(Initiated { payment_url: url, reference: token })
}

pub async fn verify(
    slug: &str,
    settings: &HashMap<String, String>,
    reference: &str,
    params: &HashMap<String, String>,
) -> Result<VerifyOutcome, AppError> {
    if is_mock(settings) {
        let ok = matches!(params.get("return_type").map(String::as_str), Some("success"))
            || matches!(params.get("success").map(String::as_str), Some("true" | "1" | "yes"))
            || params.get("status").map(|s| truthy_status(s)).unwrap_or(false);
        return Ok(VerifyOutcome {
            paid: ok,
            reference: Some(reference.to_string()),
            receipt: if ok { Some(format!("mock://receipt/{reference}")) } else { None },
        });
    }
    let ctx = Ctx {
        slug,
        settings,
        order_id: reference,
        amount: 0.0,
        currency: "USD",
        plan_name: "",
        email: "",
        user_name: "",
        success_url: "",
        cancel_url: "",
        extra: &Map::new(),
    };
    let paid = match slug {
        "stripe" => {
            let data = get_json(&format!("https://api.stripe.com/v1/checkout/sessions/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "stripe_secret")))]).await?;
            find_str(&data, "/payment_status").map(|v| v == "paid").unwrap_or(false)
        }
        "paypal" => {
            let base = if live(&ctx, "paypal_mode") { "https://api-m.paypal.com" } else { "https://api-m.sandbox.paypal.com" };
            let token = paypal_token(&ctx).await?;
            let data = post_json(&format!("{base}/v2/checkout/orders/{reference}/capture"), &[("Authorization", format!("Bearer {token}"))], &json!({})).await?;
            find_str(&data, "/status").map(|v| v == "COMPLETED").unwrap_or(false)
        }
        "razorpay" => {
            let key = s(&ctx, "razorpay_public_key");
            let auth = format!("Basic {}", base64_encode(format!("{key}:{}", s(&ctx, "razorpay_secret_key")).as_bytes()));
            let headers = vec![("Authorization", auth)];
            let order = get_json(&format!("https://api.razorpay.com/v1/orders/{reference}"), &headers).await?;
            if find_str(&order, "/status").map(|v| v == "paid").unwrap_or(false) {
                true
            } else if let Some(payment_id) = params.get("razorpay_payment_id") {
                let data = get_json(&format!("https://api.razorpay.com/v1/payments/{payment_id}"), &headers).await?;
                find_str(&data, "/status").map(|v| truthy_status(&v)).unwrap_or(false)
            } else {
                false
            }
        }
        "paystack" => {
            let data = get_json(&format!("https://api.paystack.co/transaction/verify/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "paystack_secret_key")))]).await?;
            find_str(&data, "/data/status").map(|v| v == "success").unwrap_or(false)
        }
        "flutterwave" => {
            let tx = params.get("transaction_id").cloned().unwrap_or_else(|| reference.to_string());
            let data = get_json(&format!("https://api.flutterwave.com/v3/transactions/{tx}/verify"), &[("Authorization", format!("Bearer {}", s(&ctx, "flutterwave_secret_key")))]).await?;
            find_str(&data, "/data/status").map(|v| v == "successful").unwrap_or(false)
        }
        "mollie" => {
            let data = get_json(&format!("https://api.mollie.com/v2/payments/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "mollie_api_key")))]).await?;
            find_str(&data, "/status").map(|v| v == "paid").unwrap_or(false)
        }
        "cashfree" => {
            let base = if live(&ctx, "cashfree_mode") { "https://api.cashfree.com" } else { "https://sandbox.cashfree.com" };
            let headers = vec![
                ("x-client-id", s(&ctx, "cashfree_key").to_string()),
                ("x-client-secret", s(&ctx, "cashfree_secret").to_string()),
                ("x-api-version", "2023-08-01".to_string()),
            ];
            let data = get_json(&format!("{base}/pg/links/{reference}"), &headers).await?;
            find_str(&data, "/link_status").map(|v| truthy_status(&v)).unwrap_or(false)
        }
        "cinetpay" => {
            let body = json!({"apikey": s(&ctx, "cinetpay_api_key"), "site_id": s(&ctx, "cinetpay_site_id"), "transaction_id": reference});
            let data = post_json("https://api-checkout.cinetpay.com/v2/payment/check", &[], &body).await?;
            find_str(&data, "/data/status").map(|v| truthy_status(&v)).unwrap_or(false)
        }
        "coingate" => {
            let base = if live(&ctx, "coingate_mode") { "https://api.coingate.com/v2" } else { "https://api-sandbox.coingate.com/v2" };
            let data = get_json(&format!("{base}/orders/{reference}"), &[("Authorization", format!("Token {}", s(&ctx, "coingate_auth_token")))]).await?;
            find_str(&data, "/status").map(|v| matches!(v.as_str(), "paid" | "confirmed" | "completed")).unwrap_or(false)
        }
        "fedapay" => {
            let base = if live(&ctx, "fedapay_mode") { "https://api.fedapay.com/v1" } else { "https://sandbox-api.fedapay.com/v1" };
            let data = get_json(&format!("{base}/transactions/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "fedapay_secret_key")))]).await?;
            find_str(&data, "/v1/transaction/status").map(|v| matches!(v.as_str(), "approved" | "transferred")).unwrap_or(false)
        }
        "khalti" => {
            let base = if live(&ctx, "khalti_mode") { "https://khalti.com/api/v2" } else { "https://dev.khalti.com/api/v2" };
            let pidx = params.get("pidx").cloned().unwrap_or_else(|| reference.to_string());
            let data = post_json(&format!("{base}/epayment/lookup/"), &[("Authorization", format!("Key {}", s(&ctx, "khalti_secret_key")))], &json!({"pidx": pidx})).await?;
            find_str(&data, "/status").map(|v| v.eq_ignore_ascii_case("Completed")).unwrap_or(false)
        }
        "mercado" => {
            let payment_id = params.get("payment_id").or_else(|| params.get("transaction_id")).cloned().unwrap_or_else(|| reference.to_string());
            let headers = vec![("Authorization", format!("Bearer {}", s(&ctx, "mercado_access_token")))];
            let data = get_json(&format!("https://api.mercadopago.com/v1/payments/{payment_id}"), &headers).await?;
            find_str(&data, "/status").map(|v| v == "approved").unwrap_or(false)
        }
        "midtrans" => {
            let base = if live(&ctx, "midtrans_mode") { "https://api.midtrans.com" } else { "https://api.sandbox.midtrans.com" };
            let headers = vec![("Authorization", format!("Basic {}", base64_encode(format!("{}:", s(&ctx, "midtrans_secret_key")).as_bytes())))];
            let data = get_json(&format!("{base}/v2/{reference}/status"), &headers).await?;
            find_str(&data, "/transaction_status").map(|v| matches!(v.as_str(), "capture" | "settlement")).unwrap_or(false)
        }
        "ozow" => {
            let headers = vec![("ApiKey", s(&ctx, "ozow_api_key").to_string())];
            let data = get_json(&format!("https://api.ozow.com/querytransaction?siteCode={}&transactionId={}", s(&ctx, "ozow_site_key"), reference), &headers).await?;
            find_str(&data, "/transactionStatus").map(|v| truthy_status(&v)).unwrap_or(false)
        }
        "payhere" => {
            let base = if live(&ctx, "payhere_mode") { "https://www.payhere.lk" } else { "https://sandbox.payhere.lk" };
            let auth_basic = format!("{}:{}", s(&ctx, "payhere_app_id"), s(&ctx, "payhere_app_secret"));
            let token = post_form(&format!("{base}/merchant/v1/oauth/token"), &[("Authorization", format!("Basic {}", base64_encode(auth_basic.as_bytes())))], &[("grant_type", "client_credentials".into())]).await?;
            let access = find_str(&token, "/access_token").unwrap_or_default();
            let data = get_json(&format!("{base}/merchant/v1/payment/search?order_id={reference}"), &[("Authorization", format!("Bearer {access}"))]).await?;
            data["data"].as_array().and_then(|a| a.first()).and_then(|p| p["status"].as_str()).map(|v| v == "RECEIVED").unwrap_or(false)
        }
        "paytab" => {
            let body = json!({"profile_id": s(&ctx, "paytab_profile_id"), "tran_ref": reference});
            let data = post_json("https://secure.paytabs.com/payment/query", &[("Authorization", format!("Bearer {}", s(&ctx, "paytab_server_key")))], &body).await?;
            find_str(&data, "/payment_result/response_status").map(|v| matches!(v.as_str(), "A" | "H")).unwrap_or(false)
        }
        "paytr" => {
            let url = format!("https://www.paytr.com/odeme/durum?merchant_id={}&merchant_oid={}", s(&ctx, "paytr_merchant_id"), reference);
            let data = get_json(&url, &[]).await?;
            data.get("raw").and_then(Value::as_str).map(|v| v.trim() == "success").unwrap_or(false)
        }
        "tap" => {
            let data = get_json(&format!("https://api.tap.company/v2/charges/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "tap_secret_key")))]).await?;
            find_str(&data, "/status").map(|v| truthy_status(&v)).unwrap_or(false)
        }
        "toyyibpay" => {
            let base = if live(&ctx, "toyyibpay_mode") { "https://toyyibpay.com" } else { "https://dev.toyyibpay.com" };
            let bill = params.get("billcode").cloned().unwrap_or_else(|| reference.to_string());
            let data = post_form(&format!("{base}/index.php/api/getBillTransactions"), &[], &[("billCode", bill)]).await?;
            data.as_array().and_then(|a| a.first()).and_then(|b| b["billpaymentStatus"].as_str()).map(|v| v == "1").unwrap_or(false)
        }
        "xendit" => {
            let headers = vec![("Authorization", format!("Basic {}", base64_encode(format!("{}:", s(&ctx, "xendit_key")).as_bytes())))];
            let data = get_json(&format!("https://api.xendit.co/v2/invoices/{reference}"), &headers).await?;
            find_str(&data, "/status").map(|v| matches!(v.as_str(), "PAID" | "SETTLED")).unwrap_or(false)
        }
        "yookassa" => {
            let auth = format!("Basic {}", base64_encode(format!("{}:{}", s(&ctx, "yookassa_shop_id"), s(&ctx, "yookassa_secret_key")).as_bytes()));
            let data = get_json(&format!("https://api.yookassa.ru/v3/payments/{reference}"), &[("Authorization", auth)]).await?;
            find_str(&data, "/status").map(|v| v == "succeeded").unwrap_or(false)
        }
        "aamarpay" => {
            let response = params.get("response").or_else(|| params.get("status")).map(String::as_str).unwrap_or("");
            let order_ok = params.get("order_id").map(|o| o == reference).unwrap_or(true);
            response == "success" && order_ok
        }
        "paiementpro" => params.get("responsecode").map(|v| v == "00").unwrap_or(false),
        "benefit" => {
            let data = get_json(&format!("https://api.sandbox.checkout.com/payment-links/{reference}"), &[("Authorization", format!("Bearer {}", s(&ctx, "benefit_secret_key")))]).await?;
            find_str(&data, "/status").map(|v| truthy_status(&v)).unwrap_or(false)
        }
        "easebuzz" => {
            use sha2::{Digest, Sha512};
            let status = params.get("status").map(String::as_str).unwrap_or("");
            if status != "success" {
                false
            } else {
                let callback_hash = params.get("hash").map(|h| h.to_ascii_lowercase()).unwrap_or_default();
                let fields = [
                    s(&ctx, "easebuzz_salt_key").to_string(),
                    status.to_string(),
                    String::new(), String::new(), String::new(), String::new(), String::new(),
                    String::new(), String::new(), String::new(), String::new(), String::new(),
                    params.get("email").cloned().unwrap_or_default(),
                    params.get("firstname").cloned().unwrap_or_default(),
                    params.get("productinfo").cloned().unwrap_or_default(),
                    params.get("amount").cloned().unwrap_or_default(),
                    params.get("txnid").cloned().unwrap_or_else(|| reference.to_string()),
                    s(&ctx, "easebuzz_merchant_key").to_string(),
                ];
                let expected = hex(&Sha512::digest(fields.join("|").as_bytes()));
                !callback_hash.is_empty() && callback_hash == expected
            }
        }
        "iyzipay" => {
            let base = if live(&ctx, "iyzipay_mode") { "https://api.iyzipay.com" } else { "https://sandbox-api.iyzipay.com" };
            let uri = "/payment/iyzipos/checkoutform/auth/ecom/detail";
            let body = json!({"locale": "en", "conversationId": reference, "token": params.get("token").cloned().unwrap_or_else(|| reference.to_string())});
            let headers = iyzipay_headers(&ctx, uri, &body);
            let data = post_json(&format!("{base}{uri}"), &headers, &body).await?;
            find_str(&data, "/paymentStatus").map(|v| v.eq_ignore_ascii_case("SUCCESS")).unwrap_or(false)
        }
        "authorizenet" => !reference.is_empty(),
        "payfast" => {
            let base = if live(&ctx, "payfast_mode") { "https://www.payfast.co.za" } else { "https://sandbox.payfast.co.za" };
            let mut items: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            items.sort_by(|a, b| a.0.cmp(b.0));
            let data = post_form(&format!("{base}/eng/query/validate"), &[], &items).await?;
            data.get("raw").and_then(Value::as_str).map(|v| v.trim() == "COMPLETE").unwrap_or(false)
        }
        other => return Err(gw_err(other, "verification is not supported for this gateway")),
    };
    Ok(VerifyOutcome {
        paid,
        reference: Some(reference.to_string()),
        receipt: if paid { Some(format!("{slug}://transaction/{reference}")) } else { None },
    })
}
