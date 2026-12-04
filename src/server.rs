use std::sync::Arc;

use chrono::Duration as ChronoDuration;
use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::{AldiClient, MAX_LIMIT, MAX_SKUS, OfferDay, SearchOpts, StoreOpts};
use crate::types::{CategoryNode, Product, SearchMeta};

#[derive(Clone)]
pub struct AldiMcp {
    client: Arc<AldiClient>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

fn json_result(value: &Value) -> Result<CallToolResult, McpError> {
    let text = serde_json::to_string(value)
        .map_err(|e| McpError::internal_error(format!("serializing result: {e}"), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

fn tool_error(context: &str, err: anyhow::Error) -> McpError {
    McpError::internal_error(format!("{context}: {err:#}"), None)
}

fn facets_json(meta: &SearchMeta) -> Vec<Value> {
    meta.facets
        .iter()
        .filter(|facet| !facet.values.is_empty())
        .map(|facet| {
            let values: Vec<Value> = facet
                .values
                .iter()
                .filter(|v| v.doc_count.unwrap_or(0) > 0)
                .take(40)
                .map(|v| {
                    json!({
                        "key": v.key,
                        "label": v.label,
                        "count": v.doc_count,
                    })
                })
                .collect();
            json!({
                "param": facet.param(),
                "label": facet.localized_name,
                "values": values,
            })
        })
        .collect()
}

fn offer_days_json(days: &[OfferDay]) -> Value {
    json!({
        "count": days.len(),
        "days": days.iter().map(OfferDay::to_json).collect::<Vec<_>>(),
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchProductsArgs {
    /// Free-text search term, e.g. "Milch", "Bio Eier" or "Kürbiskernöl".
    pub q: Option<String>,
    /// Category key from list_categories, e.g. "1588161425467101".
    pub category_key: Option<String>,
    /// Restrict to products whose offer starts on this day (YYYY-MM-DD).
    pub promotion_key: Option<String>,
    /// Offer theme filter as returned by list_offer_days, e.g. "Frischekracher".
    pub theme: Option<String>,
    /// Sort order: relevance (default), price_asc or price_desc.
    pub sort: Option<String>,
    /// Page size; one of 12, 16, 24, 30, 32, 48, 60. Defaults to 24.
    pub limit: Option<u32>,
    /// Index of the first result. Defaults to 0.
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetProductArgs {
    /// ALDI article number (sku), e.g. "000000000000649385".
    pub sku: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetProductsArgs {
    /// Up to 120 ALDI article numbers (skus).
    pub skus: Vec<String>,
    /// Return the full product records instead of the compact view. Defaults to false.
    pub detailed: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListCategoriesArgs {
    /// Return a flat list with depth instead of a nested tree. Defaults to false.
    pub flat: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindStoresArgs {
    /// Latitude, e.g. 48.137154.
    pub latitude: f64,
    /// Longitude, e.g. 11.576124.
    pub longitude: f64,
    /// Search radius in kilometres. Defaults to 5.
    pub radius_km: Option<u32>,
    /// Maximum number of stores, up to 60. Defaults to 10.
    pub limit: Option<u32>,
    /// Pagination offset. Defaults to 0.
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListOfferDaysArgs {
    /// First day to probe (YYYY-MM-DD). Defaults to the Monday of the current week.
    pub from: Option<String>,
    /// Last day to probe (YYYY-MM-DD). Defaults to 14 days from today.
    pub to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetOffersArgs {
    /// Day the offers start on (YYYY-MM-DD), as listed by list_offer_days.
    pub date: String,
    /// Optional offer theme, e.g. "Frischekracher".
    pub theme: Option<String>,
    /// Maximum number of products to return. Defaults to 120, max 600.
    pub max_products: Option<u32>,
}

#[tool_router]
impl AldiMcp {
    pub fn new(client: AldiClient) -> Self {
        Self {
            client: Arc::new(client),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Full-text product search across the ALDI SÜD assortment. Supports category, offer-day and theme filters plus sorting and pagination. Returns compact product records with prices, badges and category links, and the available facets."
    ,
        input_schema = schema_for_args::<SearchProductsArgs>())]
    async fn search_products(
        &self,
        Parameters(args): Parameters<SearchProductsArgs>,
    ) -> Result<CallToolResult, McpError> {
        let limit = args.limit.unwrap_or(24);
        if args.limit.is_some() && !crate::client::ALLOWED_LIMITS.contains(&limit) {
            return Err(McpError::invalid_params(
                format!(
                    "limit must be one of {:?}, got {limit}",
                    crate::client::ALLOWED_LIMITS
                ),
                None,
            ));
        }

        if let Some(sort) = args.sort.as_deref()
            && !matches!(sort, "relevance" | "price_asc" | "price_desc")
        {
            return Err(McpError::invalid_params(
                format!("sort must be one of relevance, price_asc, price_desc, got '{sort}'"),
                None,
            ));
        }

        let response = self
            .client
            .search(&SearchOpts {
                q: args.q,
                category_key: args.category_key,
                promotion_key: args.promotion_key,
                theme: args.theme,
                sort: args.sort,
                limit,
                offset: args.offset.unwrap_or(0),
            })
            .await
            .map_err(|e| tool_error("search_products failed", e))?;

        json_result(&json!({
            "totalCount": response.meta.pagination.total_count,
            "offset": response.meta.pagination.offset,
            "limit": response.meta.pagination.limit,
            "products": response.data.iter().map(Product::compact).collect::<Vec<_>>(),
            "themes": response.meta.themes(),
            "facets": facets_json(&response.meta),
        }))
    }

    #[tool(
        description = "Fetch the complete record of one ALDI SÜD product by sku: price, packaging size, ingredients, allergens, nutrition, categories, images and badges."
    ,
        input_schema = schema_for_args::<GetProductArgs>())]
    async fn get_product(
        &self,
        Parameters(args): Parameters<GetProductArgs>,
    ) -> Result<CallToolResult, McpError> {
        let product = self
            .client
            .product(&args.sku)
            .await
            .map_err(|e| tool_error("get_product failed", e))?;
        let value = serde_json::to_value(&product)
            .map_err(|e| McpError::internal_error(format!("serializing product: {e}"), None))?;
        json_result(&json!({ "product": value }))
    }

    #[tool(
        description = "Resolve many skus in one call (max 120). Returns compact records by default or full records with detailed=true."
    ,
        input_schema = schema_for_args::<GetProductsArgs>())]
    async fn get_products(
        &self,
        Parameters(args): Parameters<GetProductsArgs>,
    ) -> Result<CallToolResult, McpError> {
        if args.skus.len() > MAX_SKUS {
            return Err(McpError::invalid_params(
                format!("at most {MAX_SKUS} skus per call, got {}", args.skus.len()),
                None,
            ));
        }

        let products = self
            .client
            .products(&args.skus)
            .await
            .map_err(|e| tool_error("get_products failed", e))?;

        let items: Vec<Value> = if args.detailed.unwrap_or(false) {
            products
                .iter()
                .map(|p| serde_json::to_value(p).unwrap_or(Value::Null))
                .collect()
        } else {
            products.iter().map(Product::compact).collect()
        };

        let requested = args.skus.len();
        json_result(&json!({
            "requested": requested,
            "found": items.len(),
            "missing": requested.saturating_sub(items.len()),
            "products": items,
        }))
    }

    #[tool(
        description = "List the ALDI SÜD product category tree with category keys (usable as category_key in search_products), names and website URLs. Set flat=true for a depth-tagged list."
    ,
        input_schema = schema_for_args::<ListCategoriesArgs>())]
    async fn list_categories(
        &self,
        Parameters(args): Parameters<ListCategoriesArgs>,
    ) -> Result<CallToolResult, McpError> {
        let tree = self
            .client
            .categories()
            .await
            .map_err(|e| tool_error("list_categories failed", e))?;

        let categories: Value = if args.flat.unwrap_or(false) {
            let mut flat = Vec::new();
            for node in &tree {
                node.flatten(0, &mut flat);
            }
            Value::Array(flat)
        } else {
            Value::Array(tree.iter().map(CategoryNode::compact_tree).collect())
        };

        json_result(&json!({ "categories": categories }))
    }

    #[tool(
        description = "Find ALDI SÜD stores near a coordinate: address, distance, opening state and available service types."
    ,
        input_schema = schema_for_args::<FindStoresArgs>())]
    async fn find_stores(
        &self,
        Parameters(args): Parameters<FindStoresArgs>,
    ) -> Result<CallToolResult, McpError> {
        let (stores, pagination) = self
            .client
            .stores(&StoreOpts {
                latitude: args.latitude,
                longitude: args.longitude,
                radius_km: args.radius_km.unwrap_or(5),
                limit: args.limit.unwrap_or(10).min(MAX_LIMIT),
                offset: args.offset.unwrap_or(0),
            })
            .await
            .map_err(|e| tool_error("find_stores failed", e))?;

        json_result(&json!({
            "totalCount": pagination.total_count,
            "offset": pagination.offset,
            "limit": pagination.limit,
            "stores": stores.iter().map(|s| s.compact()).collect::<Vec<_>>(),
        }))
    }

    #[tool(
        description = "Discover ALDI SÜD offer days in a date range. ALDI publishes offers by start day, so each day is probed individually; a full range takes a few seconds. Returns each day's product count, its themes (usable as theme in search_products/get_offers), the Saturday it runs until, and the website URL."
    ,
        input_schema = schema_for_args::<ListOfferDaysArgs>())]
    async fn list_offer_days(
        &self,
        Parameters(args): Parameters<ListOfferDaysArgs>,
    ) -> Result<CallToolResult, McpError> {
        let today = crate::client::today();
        let from = match args.from.as_deref() {
            Some(value) => crate::client::parse_date(value)
                .map_err(|e| McpError::invalid_params(format!("{e:#}"), None))?,
            None => crate::client::current_week_start(today),
        };
        let to = match args.to.as_deref() {
            Some(value) => crate::client::parse_date(value)
                .map_err(|e| McpError::invalid_params(format!("{e:#}"), None))?,
            None => today + ChronoDuration::days(14),
        };

        let days = self
            .client
            .offer_days(from, to)
            .await
            .map_err(|e| tool_error("list_offer_days failed", e))?;

        let mut value = offer_days_json(&days);
        if let Value::Object(map) = &mut value {
            map.insert("from".into(), json!(from.format("%Y-%m-%d").to_string()));
            map.insert("to".into(), json!(to.format("%Y-%m-%d").to_string()));
        }
        json_result(&value)
    }

    #[tool(
        description = "Load the products of one ALDI SÜD offer day (all pages, capped by max_products), together with the day's themes and total count. Use list_offer_days first to find valid dates."
    ,
        input_schema = schema_for_args::<GetOffersArgs>())]
    async fn get_offers(
        &self,
        Parameters(args): Parameters<GetOffersArgs>,
    ) -> Result<CallToolResult, McpError> {
        let date = crate::client::parse_date(&args.date)
            .map_err(|e| McpError::invalid_params(format!("{e:#}"), None))?;
        let max_products = args.max_products.unwrap_or(120).clamp(1, 600);

        let (products, total, themes) = self
            .client
            .all_offers(&args.date, args.theme.as_deref(), max_products)
            .await
            .map_err(|e| tool_error("get_offers failed", e))?;

        json_result(&json!({
            "date": date.format("%Y-%m-%d").to_string(),
            "validUntil": OfferDay { date, product_count: total, themes: themes.clone() }
                .valid_until()
                .format("%Y-%m-%d")
                .to_string(),
            "totalCount": total,
            "returned": products.len(),
            "truncated": (products.len() as u32) < total,
            "themes": themes,
            "products": products.iter().map(Product::compact).collect::<Vec<_>>(),
        }))
    }
}

#[tool_handler]
impl ServerHandler for AldiMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::new(
            "aldi-mcp",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(format!(
            "Unofficial, read-only access to the ALDI SÜD (Germany) product API. \
             Prices are in EUR and store-independent; the store used for pricing is service point {}. \
             Tools: search_products (full-text/category/offer-day/theme search), get_product, get_products, \
             list_categories, find_stores (lat/lon), list_offer_days (probe offer start days), get_offers. \
             Offers start on varying weekdays, so use list_offer_days instead of guessing dates.",
            self.client.service_point()
        ))
    }
}

fn schema_for_args<T: schemars::JsonSchema + 'static>() -> Arc<serde_json::Map<String, serde_json::Value>> {
    let schema = rmcp::handler::server::common::schema_for_input::<
        rmcp::handler::server::wrapper::Parameters<T>,
    >()
    .expect("valid tool input schema");
    let mut value = serde_json::Value::Object(schema.as_ref().clone());
    strip_nullable(&mut value);
    match value {
        serde_json::Value::Object(map) => Arc::new(map),
        _ => unreachable!("tool schema is an object"),
    }
}

fn strip_nullable(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Array(types)) = map.get("type") {
                let mut types = types.clone();
                types.retain(|t| t.as_str() != Some("null"));
                if types.len() == 1 {
                    map.insert("type".into(), types.pop().unwrap());
                } else if !types.is_empty() {
                    map.insert("type".into(), serde_json::Value::Array(types));
                }
            }
            if let Some(serde_json::Value::Array(branches)) = map.get_mut("anyOf") {
                branches.retain(|b| b.get("type").and_then(|t| t.as_str()) != Some("null"));
            }
            for child in map.values_mut() {
                strip_nullable(child);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                strip_nullable(item);
            }
        }
        _ => {}
    }
}
