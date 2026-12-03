//! LangChain tool that fetches a 3-day forecast from the web.
//!
//! Data source: Open-Meteo (https://open-meteo.com) – free, no API key.
//! For Germany it serves the ICON models of the Deutscher Wetterdienst (DWD).
//!   1. Geocoding API: city name  -> latitude / longitude
//!   2. Forecast API:  coordinates -> daily values for today + 2 days
use std::error::Error;

use async_trait::async_trait;
use langchain_rust::tools::Tool;
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};

const GEOCODING_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";

pub struct WeatherForecast {
    client: Client,
    days: u8,
}

impl WeatherForecast {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent("r_proj_092-weather-agent/0.1")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("HTTP client");
        Self { client, days: 3 }
    }

    /// Finds the city, preferring a match in Germany.
    async fn geocode(&self, city: &str) -> Result<Place, Box<dyn Error>> {
        let res: GeoResponse = self
            .client
            .get(GEOCODING_URL)
            .query(&[("name", city), ("count", "10"), ("language", "de"), ("format", "json")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let places = res.results.unwrap_or_default();
        places
            .iter()
            .find(|p| p.country_code.as_deref() == Some("DE"))
            .or(places.first())
            .cloned()
            .ok_or_else(|| format!("No place named '{city}' found.").into())
    }

    /// Returns a compact, model-friendly text with one line per day.
    pub async fn forecast(&self, city: &str) -> Result<String, Box<dyn Error>> {
        let place = self.geocode(city).await?;
        let days = self.days.to_string();
        let lat = place.latitude.to_string();
        let lon = place.longitude.to_string();
        let res: ForecastResponse = self
            .client
            .get(FORECAST_URL)
            .query(&[
                ("latitude", lat.as_str()),
                ("longitude", lon.as_str()),
                (
                    "daily",
                    "weather_code,temperature_2m_max,temperature_2m_min,\
                     precipitation_sum,precipitation_probability_max,wind_speed_10m_max,wind_gusts_10m_max",
                ),
                ("timezone", "Europe/Berlin"),
                ("forecast_days", days.as_str()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let d = res.daily;
        let region = [place.admin1.as_deref(), place.country.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
        let mut out = format!(
            "Forecast for {} ({region}; {:.2}°N {:.2}°E). Source: Open-Meteo (DWD ICON models for Germany).\n",
            place.name, place.latitude, place.longitude
        );
        for i in 0..d.time.len() {
            let pick = |v: &Vec<Option<f64>>| v.get(i).copied().flatten();
            let fmt = |x: Option<f64>, unit: &str| x.map_or("n/a".into(), |x| format!("{:.0}{unit}", x.round() + 0.0)); // +0.0 turns -0 into 0
            out.push_str(&format!(
                "{} {}: {}; temp {} to {}; precipitation {} (probability {}); wind max {}, gusts {}\n",
                weekday(&d.time[i]),
                d.time[i],
                d.weather_code.get(i).copied().flatten().map_or("unknown", wmo_text),
                fmt(pick(&d.temperature_2m_min), "°C"),
                fmt(pick(&d.temperature_2m_max), "°C"),
                pick(&d.precipitation_sum).map_or("n/a".into(), |x| format!("{x:.1} mm")),
                fmt(pick(&d.precipitation_probability_max), "%"),
                fmt(pick(&d.wind_speed_10m_max), " km/h"),
                fmt(pick(&d.wind_gusts_10m_max), " km/h"),
            ));
        }
        Ok(out)
    }
}

#[async_trait]
impl Tool for WeatherForecast {
    fn name(&self) -> String {
        "weather_forecast".into()
    }

    fn description(&self) -> String {
        "Fetches the current 3-day weather forecast (today, tomorrow, the day after) \
         for a city from the web. Always use this for any weather question."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "city": { "type": "string", "description": "City name, e.g. 'Stuttgart'" }
            },
            "required": ["city"]
        })
    }

    /// Small local models send `{"city": "..."}`, `{"input": "..."}` or a bare string.
    async fn parse_input(&self, input: &str) -> Value {
        let city = match serde_json::from_str::<Value>(input) {
            Ok(Value::String(s)) => s,
            Ok(v) => v["city"]
                .as_str()
                .or(v["input"].as_str())
                .or(v["location"].as_str())
                .unwrap_or(input)
                .to_string(),
            Err(_) => input.to_string(),
        };
        Value::String(city.trim().to_string())
    }

    async fn run(&self, input: Value) -> Result<String, Box<dyn Error>> {
        let city = input.as_str().ok_or("city must be a string")?;
        self.forecast(city).await
    }
}

/// Weekday of an ISO date "YYYY-MM-DD" (Sakamoto's algorithm) – so the model need not compute it.
fn weekday(date: &str) -> &'static str {
    let p: Vec<i32> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    let [mut y, m, d] = p[..] else { return "" };
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    if m < 3 {
        y -= 1;
    }
    let w = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d).rem_euclid(7);
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][w as usize]
}

/// WMO weather interpretation codes (used by Open-Meteo).
fn wmo_text(code: f64) -> &'static str {
    match code as u32 {
        0 => "clear sky",
        1 => "mainly clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51 | 53 | 55 => "drizzle",
        56 | 57 => "freezing drizzle",
        61 => "light rain",
        63 => "rain",
        65 => "heavy rain",
        66 | 67 => "freezing rain",
        71 => "light snow",
        73 => "snow",
        75 => "heavy snow",
        77 => "snow grains",
        80 | 81 => "rain showers",
        82 => "violent rain showers",
        85 | 86 => "snow showers",
        95 => "thunderstorm",
        96 | 99 => "thunderstorm with hail",
        _ => "unknown",
    }
}

#[derive(Deserialize)]
struct GeoResponse {
    results: Option<Vec<Place>>,
}

#[derive(Deserialize, Clone)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
    country: Option<String>,
    country_code: Option<String>,
    admin1: Option<String>,
}

#[derive(Deserialize)]
struct ForecastResponse {
    daily: Daily,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<Option<f64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_sum: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<f64>>,
    wind_speed_10m_max: Vec<Option<f64>>,
    wind_gusts_10m_max: Vec<Option<f64>>,
}
