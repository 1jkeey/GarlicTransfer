//! GarlicSaves: queue statistics, the free queue, the Priority Queue account
//! and the authorization of this installation.
use crate::error::{Error, Result};
use crate::files;
use crate::http::Request;
use crate::js::{list, num, Js};
use crate::bail;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT: &str = "https://garlicsaves.com";
const DAY: f64 = 86_400_000.0;

pub const SUSPENDED: &str = "GarlicSaves has closed its free queue until further notice. \
    Transfers need a Priority Queue subscription or a jailbroken PS5 as local oracle.";
pub const DAILY_LIMIT: &str = "You have reached a GarlicSaves usage limit. Check your account for details.";

/// Statistics and accounts are only read over https.
fn origin(server: &str) -> String {
    url::Url::parse(server).ok().filter(|url| url.scheme() == "https").map_or(DEFAULT.into(), |url| url.origin().ascii_serialization())
}

// ---- Statistics ----

fn count(value: &Value) -> Value {
    if value.as_u64().is_some_and(|value| value < 1 << 53) { value.clone() } else { Value::Null }
}

/// A count sent as a number or as text.
fn total(value: &Value) -> Option<u64> {
    match value {
        Value::String(text) if text.len() <= 15 && !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) => text.parse().ok(),
        value => count(value).as_u64(),
    }
}

fn amount(value: &Value) -> Value {
    value.as_f64().filter(|value| *value >= 0.0).map_or(Value::Null, num)
}

fn rate(value: &Value) -> &str {
    let text = value.text();
    let valid = text.strip_suffix('%').is_some_and(|number| {
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
        whole.len() <= 3 && digits(whole) && digits(part) && number.parse::<f64>().is_ok_and(|value| value <= 100.0)
    });
    if valid { text } else { "" }
}

pub fn parse_stats(data: &Value, now: f64) -> Result {
    let (Some(queued), Some(workers)) = (count(data.key("queued")).as_u64(), count(data.key("workers_online")).as_u64()) else {
        bail!("GarlicSaves sent statistics this app does not understand.");
    };
    let timestamp = data.key("timestamp").number();
    let updated = if timestamp > 0.0 { timestamp * 1000.0 } else { now };
    let limit = ["free_queue_limit", "free_queue_max", "free_queue_capacity", "free_queue_size"].iter()
        .find_map(|name| total(data.key(name)).filter(|limit| (1..=100_000).contains(limit)));
    let level = if workers == 0 { "down" } else if queued as f64 / workers as f64 >= 0.5 { "busy" } else { "ok" };
    Ok(json!({
        "queued": queued,
        "workersOnline": workers,
        "onlineNow": count(data.key("online_now")),
        "freeQueued": count(data.key("free_queued")),
        "freeQueueLimit": limit,
        "freeRunning": count(data.key("free_running")),
        "freeQueueClosed": data.key("free_queue_closed").as_bool(),
        "freeQueueCooldown": *data.key("free_queue_cooldown") == Value::Bool(true),
        "freeQueueReopenIn": count(data.key("free_queue_reopen_in")).as_u64().unwrap_or(0),
        "priorityQueued": count(data.key("priority_queued")),
        "priorityRunning": count(data.key("priority_running")),
        "successRate": rate(data.key("stats").key("rate")),
        "updated": files::iso(updated),
        "fresh": (-60_000.0..=600_000.0).contains(&(now - updated)),
        "level": level,
        "details": details(data),
    }))
}

fn details(data: &Value) -> Value {
    let stats = data.key("stats");
    let (mut done, mut failed, all) = (total(stats.key("done")), total(stats.key("failed")), total(stats.key("total")));
    if all.is_some_and(|all| done.unwrap_or(0) > all || failed.unwrap_or(0) > all) {
        (done, failed) = (None, None);
    }
    let mut seen = HashSet::new();
    let mut operations: Vec<Value> = list(data.key("op_stats")).iter().take(100).filter_map(|item| {
        let name = item.key("operation").text().trim();
        let (done, failed, all) = (total(item.key("done"))?, total(item.key("failed"))?, total(item.key("total"))?);
        if name.is_empty() || name.chars().count() > 80 || done > all || failed > all || !seen.insert(name.to_string()) {
            return None;
        }
        Some(json!({ "operation": name, "done": done, "failed": failed, "total": all, "rate": rate(item.key("rate")) }))
    }).collect();
    operations.sort_by_key(|item| std::cmp::Reverse(item["total"].as_u64()));
    json!({
        "totalUsers": count(data.key("total_users")), "usersPerDay": amount(data.key("users_per_day")),
        "weeklyActive": count(data.key("wau")), "weeklyJobs": count(data.key("weekly_jobs")),
        "totals": { "done": done, "failed": failed, "total": all, "perMinute": amount(stats.key("spm")), "rate": rate(stats.key("rate")),
            "keysPerMinute": amount(stats.key("ppr_submissions_per_min")), "savesPerMinute": amount(stats.key("save_submissions_per_min")) },
        "operations": operations,
    })
}

/// The last statistics, read again after four seconds.
#[derive(Default)]
pub struct Status {
    last: Mutex<Option<(Instant, Value)>>,
}

impl Status {
    /// Two askers at once share one request (the lock is held while reading).
    pub fn read(&self, server: &str, proxy: &str, force: bool) -> Result {
        let asked = Instant::now();
        let mut last = self.last.lock().unwrap();
        if let Some((at, value)) = &*last {
            if at.elapsed() < Duration::from_secs(4) && !force || *at > asked {
                return Ok(value.clone());
            }
        }
        let response = Request::get(&format!("{}/api/v1/stats", origin(server)), proxy, 15).header("Accept", "application/json").send()
            .map_err(in_time)?;
        if !response.ok() {
            bail!("GarlicSaves statistics are not available (HTTP {}).", response.status);
        }
        let strange = |_| Error::new("GarlicSaves sent statistics this app does not understand.");
        let text = response.text(2 * 1024 * 1024).map_err(in_time)?;
        let value = parse_stats(&serde_json::from_str(&text).map_err(strange)?, files::now())?;
        *last = Some((Instant::now(), value.clone()));
        Ok(value)
    }
}

fn in_time(error: Error) -> Error {
    if error.code == "TIMEOUT" { Error::coded("TIMEOUT", "GarlicSaves did not answer in time.") } else { error }
}

// ---- Free queue ----

fn matches(pattern: &'static str, cell: &'static OnceLock<regex::Regex>, text: &str) -> bool {
    cell.get_or_init(|| regex::Regex::new(pattern).unwrap()).is_match(text)
}

pub fn free_ppr_limit(text: &str) -> bool {
    text.starts_with("Free PPR limit of ") || text.starts_with("Free PPR derivations are temporarily disabled")
        || text.starts_with("The free pairing allowance on this network has been used")
}

pub fn daily_limit(text: &str) -> bool {
    static WORDS: OnceLock<regex::Regex> = OnceLock::new();
    matches(r"(?i)\b(?:daily|per[- ]day|today|24 ?h(?:ours)?)\b[^\n]{0,60}\b(?:limit|quota|jobs?)\b|\b(?:limit|quota)\b[^\n]{0,60}\b(?:daily|per[- ]day|today|24 ?h(?:ours)?)\b", &WORDS, text)
}

pub fn suspended_message(text: &str) -> bool {
    static FULL: OnceLock<regex::Regex> = OnceLock::new();
    static WORDS: OnceLock<regex::Regex> = OnceLock::new();
    !matches(r"(?i)\b(?:full|cool[- ]?down|re-?opens?|at capacity|try again in)\b", &FULL, text)
        && matches(r"(?i)\bsuspend(?:ed|s)?\b|until further notice|free (?:queue|tier|jobs|submissions)[^.]{0,40}\b(?:paused|disabled|unavailable|not available|stopped)\b|(?:priority|supporters?|paid|subscribers?)(?: members)? only|only (?:for )?(?:priority|supporters?|paid|subscribers?)", &WORDS, text)
}

/// Closed and empty means suspended; closed with jobs waiting means full.
pub fn free_queue_closed(status: &Value) -> bool {
    status.key("freeQueueClosed") == true && status.key("freeQueued") == 0
        && !status.key("freeQueueCooldown").truthy() && !status.key("freeQueueReopenIn").truthy()
}

pub fn priority_active(account: &Value) -> bool {
    account.key("state") == "ok" && account.key("membership").key("state") == "active"
}

// ---- Priority Queue account ----

fn date(value: &Value) -> Option<Value> {
    match value {
        Value::Null => Some(Value::Null),
        Value::String(text) if text.len() <= 64 => parse_date(text).map(|time| files::iso(time).into()),
        _ => None,
    }
}

fn parse_date(text: &str) -> Option<f64> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime};
    let text = text.trim();
    if let Ok(time) = DateTime::parse_from_rfc3339(text).or_else(|_| DateTime::parse_from_rfc2822(text)) {
        return Some(time.timestamp_millis() as f64);
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
        if let Ok(time) = NaiveDateTime::parse_from_str(text, format) {
            // As JavaScript: a time without zone is the time of this PC.
            return time.and_local_timezone(chrono::Local).earliest().map(|time| time.timestamp_millis() as f64);
        }
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().map(|day| day.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis() as f64)
}

fn plan(raw: &str) -> &'static str {
    let kind = raw.to_lowercase().replace(['-', ' '], "_");
    match kind.as_str() {
        "monthly" => "monthly",
        "one_time" | "onetime" | "one_off" | "oneoff" => "oneTime",
        "day_pass" | "daypass" | "24h" | "24_hour" | "24_hour_pass" | "pass_24h" => "dayPass",
        "supporter" | "supporter_65" | "supporter_65_days" => "supporter",
        // The passes of December 2026: 120 and 365 days.
        _ if ["120", "four_month", "4_month"].iter().any(|word| kind.contains(word)) => "fourMonths",
        _ if ["365", "annual", "year"].iter().any(|word| kind.contains(word)) => "annual",
        "single" | "single_use" | "pack" | "job_pack" | "jobs_pack" => "singleUse",
        _ => match kind.strip_suffix("_jobs").or_else(|| kind.strip_suffix("_job")) {
            Some(number) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => "singleUse",
            _ => "unknown",
        },
    }
}

fn allowance(limits: &Value) -> Value {
    let number = |name: &str| limits.key(name).as_i64();
    match (number("single_use_job_limit"), number("single_use_jobs_used"), number("single_use_jobs_remaining")) {
        (Some(limit), Some(used), Some(left)) if limit > 0 && used >= 0 && left >= 0 && used + left == limit => {
            json!({ "limit": limit, "used": used, "remaining": left })
        }
        _ => Value::Null,
    }
}

pub fn parse_account(data: &Value) -> Result {
    let strange = || Error::new("GarlicSaves sent account details this app does not understand.");
    let name = data.key("username").text().trim();
    if name.is_empty() || name.len() > 512 || !data.key("supporter").is_boolean() {
        return Err(strange());
    }
    Ok(json!({ "username": name, "supporter": data["supporter"], "plan": plan(data.key("subscription_type").text()),
        "supporterUntil": date(data.key("supporter_until")).ok_or_else(strange)?,
        "nextRenewal": date(data.key("next_renewal")).ok_or_else(strange)?,
        "autoRenew": data.key("auto_renew").as_bool(), "allowance": allowance(data.key("limits")) }))
}

pub fn membership(account: &Value, now: f64) -> Value {
    let plan = account["plan"].text();
    let expires = account["supporterUntil"].as_str().and_then(parse_date);
    let allowance = if ["singleUse", "dayPass"].contains(&plan) { account["allowance"].clone() } else { Value::Null };
    let used_up = allowance.key("remaining") == 0;
    let active = account["supporter"] == true && expires.is_none_or(|expires| expires > now) && !used_up;
    if !active && !used_up && expires.is_none_or(|expires| expires > now) {
        return json!({ "state": "none", "plan": plan });
    }
    let left = expires.map(|expires| (expires - now).max(0.0));
    // GarlicSaves gives one name to the 65 days, 120 days and 365 days plans: no bar for it.
    let span = match plan { "monthly" | "oneTime" => 30.0, "dayPass" => 1.0, "fourMonths" => 120.0, "annual" => 365.0, _ => 0.0 } * DAY;
    let one_payment = ["oneTime", "singleUse", "dayPass", "supporter", "fourMonths", "annual"].contains(&plan);
    json!({
        "state": if active { "active" } else { "expired" },
        "plan": plan,
        "expiresAt": account["supporterUntil"],
        "daysLeft": left.map(|left| num((left / DAY).ceil())),
        "hoursLeft": left.map(|left| num((left / 3_600_000.0).ceil())),
        "timeFraction": left.filter(|_| span > 0.0 && active).map(|left| (left / span).clamp(0.0, 1.0)),
        "allowance": allowance,
        "usedUp": used_up,
        "autoRenew": if one_payment { Value::from(false) } else { account["autoRenew"].clone() },
        "nextRenewal": if active && account["autoRenew"] == true { account["nextRenewal"].clone() } else { Value::Null },
    })
}

/// The Priority Queue status of the authorized installation.
pub fn read_account(settings: &Value) -> Value {
    let key = settings.key("workerKey").text().trim();
    if key.is_empty() {
        return json!({ "state": "unauthorized" });
    }
    let read = || -> Result {
        let address = format!("{}/api/v1/account", origin(settings.key("serverUrl").text()));
        let mut request = Request::get(&address, settings.key("proxyUrl").text(), 12)
            .header("Accept", "application/json").header("X-Worker-Key", key).header("Cache-Control", "no-store");
        let installation = settings.key("installationId").text().trim();
        if !installation.is_empty() {
            request = request.header("X-Installation-Id", installation);
        }
        let response = request.send().map_err(in_time)?;
        if response.status == 401 || response.status == 403 {
            return Ok(json!({ "state": "rejected" }));
        }
        if !response.ok() {
            bail!("GarlicSaves account status is not available (HTTP {}).", response.status);
        }
        let data = serde_json::from_str(&response.text(64 * 1024).map_err(in_time)?).unwrap_or_default();
        let account = parse_account(&data)?;
        let now = files::now();
        Ok(json!({ "state": "ok", "username": account["username"], "membership": membership(&account, now), "checked": files::iso(now) }))
    };
    read().unwrap_or_else(|error| json!({ "state": "unavailable", "error": error.message }))
}

/// Whether the active account can send cloud backups: `write` of `/api/v1/cloud/list`, as in the Library.
/// The plan does not tell, since commercial subscriptions are "monthly" too. Null when it is not verified.
pub fn with_cloud(mut status: Value, list: impl FnOnce() -> Option<Result>) -> Value {
    if status.key("membership").key("state") == "active" {
        status["membership"]["cloud"] = list().and_then(Result::ok).and_then(|answer| answer.key("write").as_bool()).into();
    }
    status
}

/// The GarlicSaves page to get or to manage the Priority Queue.
pub fn priority_page(kind: &str, server: &str) -> Result<String> {
    let page = match kind { "get" => "/plans/priority", "manage" => "/account", _ => bail!("Unknown GarlicSaves page.") };
    Ok(origin(server) + page)
}

/// Pages the Priority Queue window may show: GarlicSaves and the payment.
pub fn priority_allows(address: &str, server: &str) -> bool {
    let Ok(url) = url::Url::parse(address) else { return false };
    let host = url.host_str().unwrap_or("");
    // The plans of GarlicSaves are on their own address.
    url.scheme() == "https" && (url.origin().ascii_serialization() == origin(server) || host == "supporter.garlicsaves.com"
        || ["stripe.com", "stripe.network"].iter().any(|stripe| host == *stripe || host.ends_with(&format!(".{stripe}"))))
}

// ---- Authorization of this installation ----

fn answer(response: crate::http::Response) -> Result<(u16, bool, Value)> {
    let (status, ok) = (response.status, response.ok());
    let data = serde_json::from_str(&response.text(1024 * 1024)?)
        .map_err(|_| Error::new(format!("GarlicSaves returned an invalid response ({status})")))?;
    Ok((status, ok, data))
}

fn refusal(data: &Value, fallback: &str) -> Error {
    Error::new(if data.key("error").truthy() { data["error"].string() } else { fallback.into() })
}

pub fn authorize(server: &str, proxy: &str, name: &str, pending: impl Fn(Value)) -> Result {
    let origin = server.trim().trim_end_matches('/');
    let lower = origin.to_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        bail!("Enter a valid GarlicSaves server URL in Settings");
    }
    let ask = json!({ "name": crate::js::cut(name, 64) });
    let (_, ok, created) = answer(Request::post_json(&format!("{origin}/api/v1/device/code"), proxy, 30, &ask).send()?)?;
    if !ok {
        return Err(refusal(&created, "Could not start installation authorization"));
    }
    if ["device_code", "user_code", "verification_uri"].iter().any(|name| !created.key(name).truthy()) {
        bail!("GarlicSaves returned an incomplete authorization request");
    }
    let page = created["verification_uri"].text();
    if url::Url::parse(page).ok().is_none_or(|url| !["http", "https"].contains(&url.scheme())) {
        bail!("GarlicSaves returned an unsafe authorization URL");
    }
    pending(json!({ "userCode": created["user_code"], "verificationUri": page, "expiresIn": created.key("expires_in") }));
    let deadline = Instant::now() + Duration::from_secs(600);
    let pause = Duration::from_secs_f64(crate::js::number_or(created.key("interval"), 3.0).clamp(3.0, 60.0));
    while Instant::now() < deadline {
        std::thread::sleep(pause);
        let ask = json!({ "device_code": created["device_code"] });
        let (status, ok, result) = answer(Request::post_json(&format!("{origin}/api/v1/device/token"), proxy, 30, &ask).send()?)?;
        if status == 202 && result.key("status") == "authorization_pending" || status == 429 {
            continue;
        }
        if !ok {
            return Err(refusal(&result, "Installation authorization failed"));
        }
        if result.key("status") != "authorized" || !result.key("worker_key").truthy() || !result.key("installation_id").truthy() {
            bail!("GarlicSaves returned incomplete installation credentials");
        }
        return Ok(json!({ "workerKey": result["worker_key"], "installationId": result["installation_id"],
            "authorizedUser": result.key("username").string() }));
    }
    bail!("Installation authorization expired; try again");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_statistics() {
        let stats = parse_stats(&json!({ "queued": 12, "workers_online": 10, "free_queued": 0, "free_queue_closed": true,
            "timestamp": 1000, "stats": { "done": "9", "total": 10, "rate": "90.5%" },
            "op_stats": [{ "operation": "a", "done": 1, "failed": 0, "total": 1 }, { "operation": "b", "done": "4", "failed": 1, "total": 5 }] }), 1_000_500.0).unwrap();
        assert_eq!((&stats["level"], &stats["fresh"], &stats["successRate"]), (&json!("busy"), &json!(true), &json!("90.5%")));
        assert_eq!(stats["details"]["operations"][0]["operation"], "b");
        assert!(free_queue_closed(&stats));
        assert!(!free_queue_closed(&json!({ "freeQueueClosed": true, "freeQueued": 0, "freeQueueReopenIn": 60 })));
        assert!(parse_stats(&json!({ "queued": "12" }), 0.0).is_err());
    }

    #[test]
    fn tells_a_full_queue_from_a_closed_one() {
        assert!(suspended_message("Free submissions are suspended until further notice"));
        assert!(!suspended_message("Free queue is full, reopens in 5 minutes"));
        assert!(daily_limit("You have reached your daily limit") && daily_limit("50 jobs per day limit") && !daily_limit("Queue full"));
    }

    #[test]
    fn follows_a_membership() {
        let now = 1_700_000_000_000.0;
        let account = |data: Value| parse_account(&crate::js::merge(&json!({ "username": "a", "supporter": true }), data)).unwrap();
        let monthly = account(json!({ "subscription_type": "monthly", "supporter_until": files::iso(now + 15.0 * DAY), "auto_renew": true }));
        let state = membership(&monthly, now);
        assert_eq!((&state["state"], &state["daysLeft"], &state["timeFraction"]), (&json!("active"), &json!(15), &json!(0.5)));
        assert_eq!(membership(&monthly, now + 20.0 * DAY)["state"], "expired");
        let supporter = account(json!({ "subscription_type": "supporter", "supporter_until": files::iso(now + 120.0 * DAY) }));
        assert!(membership(&supporter, now)["timeFraction"].is_null());
        // The cloud comes from GarlicSaves, not from the name of the plan.
        let status = |now| json!({ "state": "ok", "membership": membership(&monthly, now) });
        let cloud = |answer: Option<Result>| with_cloud(status(now), || answer)["membership"]["cloud"].clone();
        assert!(status(now)["membership"]["cloud"].is_null());
        assert_eq!((cloud(Some(Ok(json!({ "write": true })))), cloud(Some(Ok(json!({ "write": false }))))), (json!(true), json!(false)));
        for unverified in [None, Some(Err(Error::new("Could not reach GarlicSaves."))), Some(Ok(Value::Null)), Some(Ok(json!({ "write": "yes" })))] {
            assert!(cloud(unverified).is_null());
        }
        let ended = status(now + 20.0 * DAY);
        assert_eq!(with_cloud(ended.clone(), || panic!("nothing to ask for a plan that ended")), ended);
        assert!(free_ppr_limit("Free PPR limit of 15 derivations per 12 hours reached."));
        assert!(!free_ppr_limit("Priority accounts are limited to 15 jobs per minute."));
        let pack = account(json!({ "subscription_type": "20 jobs", "limits": { "single_use_job_limit": 20, "single_use_jobs_used": 20, "single_use_jobs_remaining": 0 } }));
        assert_eq!((&membership(&pack, now)["state"], &membership(&pack, now)["usedUp"]), (&json!("expired"), &json!(true)));
        assert_eq!(membership(&parse_account(&json!({ "username": "a", "supporter": false })).unwrap(), now)["state"], "none");
        assert!(priority_allows("https://checkout.stripe.com/x", DEFAULT) && !priority_allows("https://stripe.com.evil.org", DEFAULT));
        assert_eq!(priority_page("get", "http://other").unwrap(), "https://garlicsaves.com/plans/priority");
    }
}
