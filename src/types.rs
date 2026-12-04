use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const STORE_BASE: &str = "https://www.aldi-sued.de";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Product {
    pub sku: String,
    pub name: String,
    pub brand_name: Option<String>,
    pub description: Option<String>,
    pub url_slug_text: Option<String>,
    pub canonical: Option<String>,
    pub selling_size: Option<String>,
    pub content_unit: Option<String>,
    pub ingredients: Option<String>,
    pub abstract_sku: Option<String>,
    pub not_for_sale: bool,
    pub price: Price,
    pub categories: Vec<CategoryRef>,
    pub assets: Vec<Asset>,
    pub badges: Vec<BadgeGroup>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Price {
    pub amount: Option<i64>,
    pub amount_relevant: Option<i64>,
    pub amount_relevant_display: Option<String>,
    pub comparison: Option<i64>,
    pub comparison_display: Option<String>,
    pub currency_code: Option<String>,
    pub currency_symbol: Option<String>,
    pub was_price_display: Option<String>,
    pub savings_display: Option<String>,
    pub fee_text: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryRef {
    pub id: String,
    pub name: String,
    pub url_slug_text: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asset {
    pub url: String,
    pub asset_type: Option<String>,
    pub mime_type: Option<String>,
    pub alt: Option<String>,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BadgeGroup {
    pub position: Option<String>,
    pub items: Vec<Badge>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Badge {
    pub display_text: Option<String>,
    pub alt: Option<String>,
    pub color: Option<String>,
    pub mime_type: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryNode {
    pub key: String,
    pub name: String,
    pub url_slug_text: Option<String>,
    pub children: Vec<CategoryNode>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Store {
    pub id: String,
    pub name: String,
    pub distance: Option<String>,
    pub is_open_now: Option<bool>,
    pub address: StoreAddress,
    pub available_customer_service_types: Vec<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StoreAddress {
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub zip_code: Option<String>,
    pub district: Option<String>,
    pub region_name: Option<String>,
    pub country_iso_code: Option<String>,
    pub latitude: Option<String>,
    pub longitude: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchMeta {
    pub pagination: Pagination,
    pub facets: Vec<Facet>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pagination {
    pub offset: u32,
    pub limit: u32,
    pub total_count: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Facet {
    pub name: String,
    pub localized_name: Option<String>,
    pub doc_count: Option<u32>,
    pub config: FacetConfig,
    pub values: Vec<FacetValue>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FacetConfig {
    pub parameter_name: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FacetValue {
    pub key: String,
    pub label: String,
    pub doc_count: Option<u32>,
    pub is_selected: Option<bool>,
    pub children: Vec<FacetValue>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchResponse {
    pub meta: SearchMeta,
    pub data: Vec<Product>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Theme {
    pub name: String,
    pub count: u32,
}

impl Facet {
    pub fn param(&self) -> &str {
        self.config.parameter_name.as_deref().unwrap_or(&self.name)
    }
}

impl SearchMeta {
    pub fn themes(&self) -> Vec<Theme> {
        self.facets
            .iter()
            .find(|f| f.param() == "theme" || f.name.eq_ignore_ascii_case("themenfilter"))
            .map(|f| {
                f.values
                    .iter()
                    .filter(|v| v.doc_count.unwrap_or(0) > 0)
                    .map(|v| Theme {
                        name: v.label.clone(),
                        count: v.doc_count.unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Product {
    pub fn image_url(&self) -> Option<String> {
        let asset = self
            .assets
            .iter()
            .find(|a| a.asset_type.as_deref() == Some("FR01"))
            .or_else(|| self.assets.first())?;

        let slug = self.url_slug_text.clone().unwrap_or_default();
        Some(
            asset
                .url
                .replace("{width}", "500")
                .replace("{slug}", &slug),
        )
    }

    pub fn badges(&self) -> Vec<String> {
        self.badges
            .iter()
            .flat_map(|g| g.items.iter())
            .filter_map(|b| b.display_text.clone().or_else(|| b.alt.clone()))
            .collect()
    }

    pub fn category_links(&self) -> Vec<Value> {
        self.categories
            .iter()
            .map(|c| {
                let url = match &c.url_slug_text {
                    Some(slug) if !slug.is_empty() => {
                        format!("{STORE_BASE}/produkte/{slug}/k/{}", c.id)
                    }
                    _ => format!("{STORE_BASE}/produkte"),
                };
                json!({ "id": c.id, "name": c.name, "url": url })
            })
            .collect()
    }

    pub fn price_json(&self) -> Value {
        json!({
            "display": self.price.amount_relevant_display,
            "amountCents": self.price.amount_relevant,
            "comparisonDisplay": self.price.comparison_display,
            "wasPriceDisplay": self.price.was_price_display,
            "savingsDisplay": self.price.savings_display,
            "feeText": self.price.fee_text,
            "currency": self.price.currency_code,
        })
    }

    pub fn compact(&self) -> Value {
        json!({
            "sku": self.sku,
            "name": self.name,
            "brand": self.brand_name,
            "size": self.selling_size,
            "price": self.price_json(),
            "unit": self.content_unit,
            "badges": self.badges(),
            "categories": self.category_links(),
            "image": self.image_url(),
            "slug": self.url_slug_text,
        })
    }
}

impl CategoryNode {
    pub fn url(&self) -> String {
        match &self.url_slug_text {
            Some(slug) if !slug.is_empty() => format!("{STORE_BASE}/produkte/{slug}/k/{}", self.key),
            _ => format!("{STORE_BASE}/produkte"),
        }
    }

    pub fn compact_tree(&self) -> Value {
        json!({
            "key": self.key,
            "name": self.name,
            "url": self.url(),
            "children": self.children.iter().map(|c| c.compact_tree()).collect::<Vec<_>>(),
        })
    }

    pub fn flatten(&self, depth: usize, out: &mut Vec<Value>) {
        out.push(json!({
            "key": self.key,
            "name": self.name,
            "url": self.url(),
            "depth": depth,
        }));
        for child in &self.children {
            child.flatten(depth + 1, out);
        }
    }
}

impl Store {
    pub fn compact(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "street": self.address.address1,
            "zip": self.address.zip_code,
            "city": self.address.city,
            "district": self.address.district,
            "latitude": self.address.latitude,
            "longitude": self.address.longitude,
            "distance": self.distance,
            "openNow": self.is_open_now,
            "serviceTypes": self.available_customer_service_types,
            "url": format!("{STORE_BASE}/filialen"),
        })
    }
}
