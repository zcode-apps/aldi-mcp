use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::types::{CategoryNode, Pagination, Product, SearchMeta, SearchResponse, Store, Theme};

pub const ALLOWED_LIMITS: [u32; 7] = [12, 16, 24, 30, 32, 48, 60];
pub const MAX_LIMIT: u32 = 60;
pub const MAX_SKUS: usize = 120;

const REQUEST_DELAY: Duration = Duration::from_millis(400);
const ATTEMPTS: u32 = 3;
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Default)]
pub struct SearchOpts {
    pub q: Option<String>,
    pub category_key: Option<String>,
    pub promotion_key: Option<String>,
    pub theme: Option<String>,
    pub sort: Option<String>,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone)]
pub struct StoreOpts {
    pub latitude: f64,
    pub longitude: f64,
    pub radius_km: u32,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Deserialize)]
struct Envelope<T> {
    data: T,
}

#[derive(Debug, Clone)]
pub struct OfferDay {
    pub date: NaiveDate,
    pub product_count: u32,
    pub themes: Vec<Theme>,
}

impl OfferDay {
    pub fn valid_until(&self) -> NaiveDate {
        let until_saturday = (6 - self.date.weekday().num_days_from_monday() as i64) % 7;
        self.date + ChronoDuration::days(until_saturday)
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "date": self.date.format("%Y-%m-%d").to_string(),
            "validUntil": self.valid_until().format("%Y-%m-%d").to_string(),
            "productCount": self.product_count,
            "themes": self.themes,
            "url": format!("https://www.aldi-sued.de/angebote/{}", self.date.format("%Y-%m-%d")),
        })
    }
}

pub struct AldiClient {
    http: reqwest::Client,
    base: String,
    service_point: String,
    service_type: String,
    currency: String,
    gate: Mutex<Option<Instant>>,
}

impl AldiClient {
    pub fn new(base: impl Into<String>, service_point: impl Into<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(10)
            .build()
            .context("building HTTP client")?;

        Ok(Self {
            http,
            base: base.into().trim_end_matches('/').to_owned(),
            service_point: service_point.into(),
            service_type: "walk-in".to_owned(),
            currency: "EUR".to_owned(),
            gate: Mutex::new(None),
        })
    }

    pub fn service_point(&self) -> &str {
        &self.service_point
    }

    async fn pace(&self) {
        let mut last = self.gate.lock().await;
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if elapsed < REQUEST_DELAY {
                tokio::time::sleep(REQUEST_DELAY - elapsed).await;
            }
        }
        *last = Some(Instant::now());
    }

    fn base_query(&self) -> Vec<(String, String)> {
        vec![
            ("serviceType".to_owned(), self.service_type.clone()),
            ("servicePoint".to_owned(), self.service_point.clone()),
        ]
    }

    async fn get_json(&self, path: &str, query: &[(String, String)]) -> Result<Value> {
        let url = format!("{}{path}", self.base);
        let mut last_error: Option<anyhow::Error> = None;

        for attempt in 0..ATTEMPTS {
            self.pace().await;

            let outcome = self.http.get(&url).query(query).send().await;
            match outcome {
                Ok(response) => {
                    let status = response.status();
                    let body = response.text().await.unwrap_or_default();

                    if status.is_success() {
                        return serde_json::from_str(&body).with_context(|| {
                            format!("decoding JSON from {path} (first 200 bytes: {})", preview(&body))
                        });
                    }

                    let retriable = status.as_u16() == 429 || status.is_server_error();
                    last_error = Some(anyhow!(
                        "ALDI API returned HTTP {status} for {path}: {}",
                        preview(&body)
                    ));
                    if !retriable {
                        break;
                    }
                }
                Err(err) => {
                    last_error = Some(anyhow!("request to {path} failed: {err}"));
                }
            }

            tracing::warn!(path, attempt, "retrying ALDI API request");
            tokio::time::sleep(Duration::from_millis(600 * u64::from(attempt + 1))).await;
        }

        Err(last_error.unwrap_or_else(|| anyhow!("request to {path} failed")))
    }

    pub async fn search(&self, opts: &SearchOpts) -> Result<SearchResponse> {
        let limit = if opts.limit == 0 {
            24
        } else {
            opts.limit
        };
        if !ALLOWED_LIMITS.contains(&limit) {
            bail!(
                "limit must be one of {:?}, got {limit}",
                ALLOWED_LIMITS
            );
        }

        let mut query = self.base_query();
        query.push(("currency".to_owned(), self.currency.clone()));
        query.push(("limit".to_owned(), limit.to_string()));
        query.push(("offset".to_owned(), opts.offset.to_string()));
        query.push((
            "sort".to_owned(),
            opts.sort.clone().unwrap_or_else(|| "relevance".to_owned()),
        ));
        if let Some(q) = opts.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            query.push(("q".to_owned(), q.to_owned()));
        }
        if let Some(key) = opts.category_key.as_deref().filter(|k| !k.is_empty()) {
            query.push(("categoryKey".to_owned(), key.to_owned()));
        }
        if let Some(key) = opts
            .promotion_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            validate_date(key)?;
            query.push(("promotionKey".to_owned(), key.to_owned()));
        }
        if let Some(theme) = opts.theme.as_deref().filter(|t| !t.is_empty()) {
            query.push(("theme".to_owned(), theme.to_owned()));
        }

        let value = self.get_json("/v3/product-search", &query).await?;
        serde_json::from_value(value).context("decoding product search response")
    }

    pub async fn product(&self, sku: &str) -> Result<Product> {
        let sku = sku.trim();
        if sku.is_empty() {
            bail!("sku must not be empty");
        }
        let query = self.base_query();
        let value = self
            .get_json(&format!("/v2/products/{sku}"), &query)
            .await?;
        let envelope: Envelope<Product> =
            serde_json::from_value(value).context("decoding product response")?;
        Ok(envelope.data)
    }

    pub async fn products(&self, skus: &[String]) -> Result<Vec<Product>> {
        let skus: Vec<&str> = skus
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if skus.is_empty() {
            bail!("at least one sku is required");
        }
        if skus.len() > MAX_SKUS {
            bail!("at most {MAX_SKUS} skus per call, got {}", skus.len());
        }

        let mut out = Vec::with_capacity(skus.len());
        for chunk in skus.chunks(MAX_LIMIT as usize) {
            let mut query = self.base_query();
            query.push(("skus".to_owned(), chunk.join(",")));
            query.push(("limit".to_owned(), MAX_LIMIT.to_string()));

            let value = self.get_json("/v2/products", &query).await?;
            let envelope: Envelope<Vec<Product>> =
                serde_json::from_value(value).context("decoding products response")?;
            out.extend(envelope.data);
        }
        Ok(out)
    }

    pub async fn categories(&self) -> Result<Vec<CategoryNode>> {
        let query = self.base_query();
        let value = self.get_json("/v2/product-category-tree", &query).await?;
        let envelope: Envelope<Vec<CategoryNode>> =
            serde_json::from_value(value).context("decoding category tree")?;
        Ok(envelope.data)
    }

    pub async fn stores(&self, opts: &StoreOpts) -> Result<(Vec<Store>, Pagination)> {
        let limit = opts.limit.clamp(1, MAX_LIMIT);
        let mut query = self.base_query();
        query.push(("latitude".to_owned(), format!("{:.6}", opts.latitude)));
        query.push(("longitude".to_owned(), format!("{:.6}", opts.longitude)));
        query.push(("radius".to_owned(), opts.radius_km.to_string()));
        query.push(("limit".to_owned(), limit.to_string()));
        query.push(("offset".to_owned(), opts.offset.to_string()));

        let value = self.get_json("/v2/service-points", &query).await?;
        #[derive(Deserialize)]
        struct StoreEnvelope {
            meta: SearchMeta,
            data: Vec<Store>,
        }
        let envelope: StoreEnvelope =
            serde_json::from_value(value).context("decoding service points response")?;
        Ok((envelope.data, envelope.meta.pagination))
    }

    pub async fn offer_days(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<OfferDay>> {
        if to < from {
            bail!(
                "'to' ({}) must not be before 'from' ({})",
                to.format("%Y-%m-%d"),
                from.format("%Y-%m-%d")
            );
        }
        let span = (to - from).num_days() + 1;
        if span > 31 {
            bail!("date range too large: {span} days, at most 31 allowed");
        }

        let mut days = Vec::new();
        let mut date = from;
        while date <= to {
            let response = self
                .search(&SearchOpts {
                    promotion_key: Some(date.format("%Y-%m-%d").to_string()),
                    limit: 12,
                    ..Default::default()
                })
                .await?;

            let count = response.meta.pagination.total_count;
            if count > 0 {
                days.push(OfferDay {
                    date,
                    product_count: count,
                    themes: response.meta.themes(),
                });
            }
            date += ChronoDuration::days(1);
        }
        Ok(days)
    }

    pub async fn all_offers(
        &self,
        key: &str,
        theme: Option<&str>,
        max_products: u32,
    ) -> Result<(Vec<Product>, u32, Vec<Theme>)> {
        validate_date(key)?;

        let mut products = Vec::new();
        let mut total = 0u32;
        let mut themes = Vec::new();
        let mut offset = 0u32;

        loop {
            let response = self
                .search(&SearchOpts {
                    promotion_key: Some(key.to_owned()),
                    theme: theme.map(str::to_owned),
                    limit: MAX_LIMIT,
                    offset,
                    ..Default::default()
                })
                .await?;

            if offset == 0 {
                total = response.meta.pagination.total_count;
                themes = response.meta.themes();
            }
            let received = response.data.len() as u32;
            products.extend(response.data);
            offset += received;

            if received == 0 || offset >= total || offset >= max_products {
                break;
            }
        }

        products.truncate(max_products as usize);
        Ok((products, total, themes))
    }
}

pub fn current_week_start(today: NaiveDate) -> NaiveDate {
    today - ChronoDuration::days(today.weekday().num_days_from_monday() as i64)
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn parse_date(key: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(key.trim(), "%Y-%m-%d")
        .with_context(|| format!("invalid date '{key}', expected YYYY-MM-DD"))
}

fn validate_date(key: &str) -> Result<()> {
    parse_date(key).map(|_| ())
}

fn preview(body: &str) -> String {
    let flat = body.replace(['\n', '\r'], " ");
    let truncated: String = flat.chars().take(200).collect();
    if flat.chars().count() > 200 {
        format!("{truncated}…")
    } else {
        truncated
    }
}
