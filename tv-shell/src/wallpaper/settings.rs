//! `tv.launcher.wallpaper` as rendered into launcher.json. A broken source
//! entry is skipped with a warning; the others still rotate.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use super::selector::Mode;

const MB: u64 = 1024 * 1024;
/// Commons answers at most 50 titles or files per query.
pub const MAX_PER_QUERY: u32 = 50;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Category,
    Potd,
}

/// A Commons source: what to list and which files make a wallpaper.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Wikimedia {
    pub kind: Kind,
    pub categories: Vec<String>,
    pub days: u32,
    /// Files per category.
    pub limit: u32,
    pub min_width: u32,
    /// Width over height at least this.
    pub min_aspect: f64,
    /// Words that rule a file out when its title or one of its categories
    /// holds them (or their plural with `s`), in lower case.
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Local {
    pub path: PathBuf,
}

/// One entry of `sources`, by its `type`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SourceSpec {
    Wikimedia(Wikimedia),
    Local(Local),
}

impl SourceSpec {
    fn checked(self) -> Result<Self, String> {
        match self {
            Self::Wikimedia(mut w) => {
                w.categories = w
                    .categories
                    .iter()
                    .map(|c| c.trim_start_matches("Category:").trim().to_owned())
                    .filter(|c| !c.is_empty())
                    .collect();
                if w.limit == 0 || w.days == 0 {
                    return Err("wikimedia: days and limit must be positive".into());
                }
                if w.kind == Kind::Category && w.categories.is_empty() {
                    return Err("wikimedia: no categories".into());
                }
                if !w.min_aspect.is_finite() || w.min_aspect < 0.0 {
                    return Err(format!("wikimedia: bad minAspect {}", w.min_aspect));
                }
                w.days = w.days.min(MAX_PER_QUERY);
                w.exclude = w.exclude.iter().map(|word| word.to_lowercase()).collect();
                Ok(Self::Wikimedia(w))
            }
            local @ Self::Local(_) => Ok(local),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enable: bool,
    pub sources: Vec<SourceSpec>,
    pub mode: Mode,
    pub interval: Duration,
    pub attribution: bool,
    pub cache_bytes: u64,
    pub user_agent: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    enable: bool,
    sources: Vec<Value>,
    mode: Mode,
    interval: String,
    attribution: bool,
    cache: Cache,
    user_agent: String,
}

#[derive(Deserialize)]
struct Cache {
    size: u64,
}

/// The longest interval: a year (the Nix type bounds it as well).
pub const MAX_INTERVAL: Duration = Duration::from_secs(365 * 86400);

/// `10min`, `30s`, `2h`, `1d`.
pub fn interval(text: &str) -> Result<Duration, String> {
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: u64 = number
        .parse()
        .map_err(|_| format!("bad interval {text:?}"))?;
    let seconds = match unit {
        "s" => 1,
        "min" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => return Err(format!("bad interval unit in {text:?}")),
    };
    if number == 0 {
        return Err(format!("interval {text:?} is zero"));
    }
    number
        .checked_mul(seconds)
        .filter(|s| *s <= MAX_INTERVAL.as_secs())
        .map(Duration::from_secs)
        .ok_or_else(|| {
            format!(
                "interval {text:?} is longer than {} days",
                MAX_INTERVAL.as_secs() / 86400
            )
        })
}

impl Settings {
    /// The settings and what was skipped; an error when the section as a
    /// whole is unusable (the wallpaper is then off).
    pub fn parse(value: &Value) -> Result<(Self, Vec<String>), String> {
        let raw: Raw = serde_json::from_value(value.clone())
            .map_err(|e| format!("wallpaper settings: {e}"))?;
        let mut warnings = Vec::new();
        let mut sources = Vec::new();
        for (index, entry) in raw.sources.into_iter().enumerate() {
            match serde_json::from_value::<SourceSpec>(entry)
                .map_err(|e| e.to_string())
                .and_then(SourceSpec::checked)
            {
                Ok(spec) => sources.push(spec),
                Err(e) => warnings.push(format!("source {index}: {e}")),
            }
        }
        Ok((
            Self {
                enable: raw.enable,
                sources,
                mode: raw.mode,
                interval: interval(&raw.interval)?,
                attribution: raw.attribution,
                cache_bytes: raw.cache.size * MB,
                user_agent: raw.user_agent,
            },
            warnings,
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rendered() -> Value {
        json!({
            "enable": true,
            "mode": "random",
            "interval": "10min",
            "attribution": true,
            "cache": {"size": 200},
            "userAgent": "nixos-tv-launcher/0.2.0 (personal TV launcher)",
            "sources": [
                {"type": "wikimedia", "kind": "category", "categories": ["Category:Sunsets", "Lakes", " "], "days": 400, "limit": 100, "minWidth": 1920, "minAspect": 1.45, "exclude": ["Painting"]},
                {"type": "local", "path": "/srv/pictures"}
            ]
        })
    }

    #[test]
    fn reads_the_rendered_settings() {
        let (settings, warnings) = Settings::parse(&rendered()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(settings.mode, Mode::Random);
        assert_eq!(settings.interval, Duration::from_secs(600));
        assert_eq!(settings.cache_bytes, 200 * MB);
        assert_eq!(
            settings.sources,
            [
                SourceSpec::Wikimedia(Wikimedia {
                    kind: Kind::Category,
                    categories: vec!["Sunsets".into(), "Lakes".into()],
                    days: 50,
                    limit: 100,
                    min_width: 1920,
                    min_aspect: 1.45,
                    exclude: vec!["painting".into()],
                }),
                SourceSpec::Local(Local {
                    path: "/srv/pictures".into()
                })
            ]
        );
    }

    #[test]
    fn a_broken_source_is_skipped() {
        let mut value = rendered();
        value["sources"] = json!([
            {"type": "immich", "album": "x"},
            {"type": "wikimedia", "kind": "potd", "categories": [], "days": 0, "limit": 1, "minWidth": 0, "minAspect": 0, "exclude": []},
            {"type": "wikimedia", "kind": "category", "categories": ["Category:"], "days": 1, "limit": 1, "minWidth": 0, "minAspect": 0, "exclude": []},
            {"type": "wikimedia", "kind": "category", "categories": ["A"], "days": 1, "limit": 1, "minWidth": 0, "minAspect": -1, "exclude": []},
            {"type": "wikimedia", "kind": "category", "category": "A", "days": 1, "limit": 1},
            {"type": "local"},
            {"type": "local", "path": "/ok"}
        ]);
        let (settings, warnings) = Settings::parse(&value).unwrap();
        assert_eq!(settings.sources.len(), 1);
        assert_eq!(warnings.len(), 6, "{warnings:?}");
    }

    #[test]
    fn intervals() {
        assert_eq!(interval("30s").unwrap(), Duration::from_secs(30));
        assert_eq!(interval("2h").unwrap(), Duration::from_secs(7200));
        assert_eq!(interval("1d").unwrap(), Duration::from_secs(86400));
        assert_eq!(interval("365d").unwrap(), MAX_INTERVAL);
        for bad in [
            "",
            "min",
            "0s",
            "5 min",
            "5m",
            "-1s",
            "366d",
            "99999999999999999999h",
            "18446744073709551615d",
        ] {
            assert!(interval(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missing_section_is_an_error() {
        assert!(Settings::parse(&Value::Null).is_err());
        let mut value = rendered();
        value["mode"] = json!("shuffle");
        assert!(Settings::parse(&value).is_err());
    }
}
