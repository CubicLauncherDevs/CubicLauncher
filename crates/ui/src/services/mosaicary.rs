use std::collections::{HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

pub const MOSAICARY_SITE: &str = "https://mosaicary.com";
pub const MOSAICARY_REPO: &str = "https://github.com/MopicMP/mosaicary";
pub const CATALOG_PAGE_SIZE: usize = 24;
pub const CATALOG_TAGS_MOST: usize = 10;
pub const CATALOG_KEPT_PAGES: u32 = 20;
pub const CATALOG_CATEGORIES: [&str; 4] = ["girls", "boys", "characters", "creatures"];
pub const CATALOG_SORTS: [&str; 3] = ["new", "popular", "downloads"];

const KEPT_MS: Duration = Duration::from_secs(5 * 60);
const KEPT_MOST: usize = 8;
const USER_AGENT: &str = "CubicLauncher/27.0.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogFilters {
    pub query: String,
    pub arms: String,
    pub category: String,
    pub sort: String,
    pub eyes: bool,
    pub tags: Vec<String>,
    pub tags_all: bool,
}

impl Default for CatalogFilters {
    fn default() -> Self {
        Self {
            query: String::new(),
            arms: "any".to_string(),
            category: "any".to_string(),
            sort: "new".to_string(),
            eyes: false,
            tags: Vec::new(),
            tags_all: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogTag {
    pub tag: String,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogSkin {
    pub id: String,
    pub name: String,
    pub model: String,
    pub png: String,
    pub picture: String,
    pub live: Option<String>,
    pub page: String,
    pub credit: Option<String>,
    pub worn: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogPage {
    pub skins: Vec<CatalogSkin>,
    pub page: u32,
    pub pages: u32,
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(20))
            .build()
            .expect("no se pudo crear el cliente HTTP de Mosaicary")
    })
}

fn from_mosaicary(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?;
    text.starts_with(&format!("{MOSAICARY_SITE}/"))
        .then(|| text.to_string())
}

fn name_of(value: Option<&Value>) -> Option<String> {
    let name = value?.get("name")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn number_of(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|number| number.is_finite())
}

pub fn catalog_view_url(png: &str) -> String {
    let Ok(mut url) = url::Url::parse(png) else {
        return png.to_string();
    };
    let mut pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if let Some(pair) = pairs.iter_mut().find(|pair| pair.0 == "for") {
        pair.1 = "view".to_string();
    } else {
        pairs.push(("for".to_string(), "view".to_string()));
    }
    url.set_query(None);
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(&key, &value);
        }
    }
    url.to_string()
}

pub fn catalog_url(filters: &CatalogFilters, page: u32) -> String {
    let mut url = url::Url::parse(&format!("{MOSAICARY_SITE}/api/skins"))
        .expect("la URL base de Mosaicary es válida");
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("size", "64");
        pairs.append_pair("per", &CATALOG_PAGE_SIZE.to_string());
        pairs.append_pair("page", &page.max(1).to_string());
        let words: String = filters.query.trim().chars().take(100).collect();
        if !words.is_empty() {
            pairs.append_pair("q", &words);
        }
        if filters.arms != "any" {
            pairs.append_pair("arms", &filters.arms);
        }
        if filters.category != "any" {
            pairs.append_pair("category", &filters.category);
        }
        if filters.sort != "new" {
            pairs.append_pair("sort", &filters.sort);
        }
        if filters.eyes {
            pairs.append_pair("eyes", "1");
        }
        let mut tags = filters.tags.clone();
        tags.sort();
        tags.dedup();
        tags.truncate(CATALOG_TAGS_MOST);
        if !tags.is_empty() {
            pairs.append_pair("tag", &tags.join(","));
            if filters.tags_all && tags.len() > 1 {
                pairs.append_pair("tags", "all");
            }
        }
    }
    url.to_string()
}

pub async fn fetch_tags() -> Result<Vec<CatalogTag>, String> {
    let response = client()
        .get(format!("{MOSAICARY_SITE}/api/skins/tags?size=64"))
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("Mosaicary: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Mosaicary: HTTP {}", response.status().as_u16()));
    }
    let data: Value = response
        .json()
        .await
        .map_err(|error| format!("Mosaicary: respuesta inválida: {error}"))?;
    Ok(parse_catalog_tags(&data))
}

pub fn parse_catalog_tags(data: &Value) -> Vec<CatalogTag> {
    let list = data
        .get("tags")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut tags = Vec::new();
    for raw in list {
        let Some(object) = raw.as_object() else {
            continue;
        };
        let Some(tag) = object.get("tag").and_then(Value::as_str) else {
            continue;
        };
        if tag.trim().is_empty() || tag.chars().count() > 60 {
            continue;
        }
        let Some(count) = object.get("count").and_then(Value::as_f64) else {
            continue;
        };
        if !count.is_finite() || count <= 0.0 {
            continue;
        }
        tags.push(CatalogTag {
            tag: tag.trim().to_string(),
            count: count.floor() as u64,
        });
    }
    tags
}

pub fn parse_catalog_page(data: &Value) -> CatalogPage {
    let list = data
        .get("skins")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut seen = HashSet::new();
    let mut skins = Vec::new();
    for raw in list {
        let Some(one) = raw.as_object() else {
            continue;
        };
        let Some(id) = one.get("id").and_then(Value::as_str) else {
            continue;
        };
        if seen.contains(id) {
            continue;
        }
        let render = from_mosaicary(one.get("render"));
        let front = from_mosaicary(one.get("front"));
        let picture = render.or(front);
        let Some(png) = from_mosaicary(one.get("png")) else {
            continue;
        };
        let Some(picture) = picture else {
            continue;
        };
        let Some(page) = from_mosaicary(one.get("page")) else {
            continue;
        };
        seen.insert(id.to_string());
        let author = name_of(one.get("author"));
        let wearer = one
            .get("wearer")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string);
        let found = one.get("found").and_then(Value::as_bool) == Some(true);
        let has_author = author.is_some();
        let credit = match author {
            Some(author) => Some(author),
            None if found => wearer,
            None => name_of(one.get("publisher")),
        };
        let name = one
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| id.to_string());
        let model = if one.get("arms").and_then(Value::as_str) == Some("slim") {
            "slim"
        } else {
            "classic"
        };
        let worn = !has_author && found && credit.is_some();
        skins.push(CatalogSkin {
            id: id.to_string(),
            name,
            model: model.to_string(),
            png,
            picture,
            live: from_mosaicary(one.get("live")),
            page,
            credit,
            worn,
        });
    }
    let page_number = number_of(data.get("page"))
        .filter(|number| *number >= 1.0)
        .map(|number| number.floor() as u32)
        .unwrap_or(1);
    let pages = number_of(data.get("pages"))
        .filter(|number| *number >= page_number as f64)
        .map(|number| number.floor() as u32)
        .unwrap_or(page_number);
    CatalogPage {
        skins,
        page: page_number,
        pages,
    }
}

struct LoadedEntry {
    key: String,
    page: CatalogPage,
    at: Instant,
}

fn loaded_cache() -> &'static Mutex<VecDeque<LoadedEntry>> {
    static CACHE: OnceLock<Mutex<VecDeque<LoadedEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn loaded_for(filters: &CatalogFilters) -> Option<CatalogPage> {
    let key = catalog_url(filters, 1);
    let cache = loaded_cache().lock().ok()?;
    let entry = cache.iter().find(|entry| entry.key == key)?;
    (entry.at.elapsed() < KEPT_MS).then(|| entry.page.clone())
}

pub fn keep_loaded(filters: &CatalogFilters, page: &CatalogPage) {
    let key = catalog_url(filters, 1);
    let kept_pages = page.page.min(CATALOG_KEPT_PAGES);
    let limit = kept_pages as usize * CATALOG_PAGE_SIZE;
    let stored = CatalogPage {
        skins: page.skins.iter().take(limit).cloned().collect(),
        page: kept_pages,
        pages: page.pages,
    };
    let Ok(mut cache) = loaded_cache().lock() else {
        return;
    };
    if let Some(position) = cache.iter().position(|entry| entry.key == key) {
        cache.remove(position);
    }
    cache.push_back(LoadedEntry {
        key,
        page: stored,
        at: Instant::now(),
    });
    while cache.len() > KEPT_MOST {
        cache.pop_front();
    }
}

pub async fn fetch_page(filters: &CatalogFilters, page: u32) -> Result<CatalogPage, String> {
    let response = client()
        .get(catalog_url(filters, page))
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| format!("Mosaicary: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Mosaicary: HTTP {}", response.status().as_u16()));
    }
    let data: Value = response
        .json()
        .await
        .map_err(|error| format!("Mosaicary: respuesta inválida: {error}"))?;
    Ok(parse_catalog_page(&data))
}
