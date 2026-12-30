//! The commands of the Help, Settings and Console pages: updates, network,
//! GarlicSaves status, history, bug report.
use crate::app::{unknown, App};
use crate::error::{Error, Result};
use crate::files;
use crate::i18n;
use crate::js::{list, merge, Js};
use crate::{bail, console, garlic, network, project, report, updates};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Links of the release notes: only these sites open.
fn note_link(address: &str) -> Result<String> {
    let url = url::Url::parse(address).map_err(|_| Error::new("Invalid link"))?;
    let known = ["github.com", "garlicsaves.com", "www.garlicsaves.com"].contains(&url.host_str().unwrap_or(""));
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || !known {
        bail!("This link is not opened from the release notes.");
    }
    Ok(url.into())
}

/// The page of GarlicSaves about a code the PS5 showed (CE-…, NW-…).
fn error_page(code: &str) -> Result<String> {
    static CODE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let code = code.trim().to_uppercase();
    if !CODE.get_or_init(|| regex::Regex::new(r"^[A-Z]{2}-\d{5,6}-\d$").unwrap()).is_match(&code) {
        bail!("Not a PS5 error code");
    }
    Ok(format!("https://garlicsaves.com/tools/error-lookup?q={code}&platform=all"))
}

impl App {
    pub(crate) fn extra_command(self: &Arc<Self>, command: &str, args: &[Value]) -> Result {
        let arg = |index: usize| args.get(index).unwrap_or(&Value::Null);
        let first = arg(0);
        match command {
            "device:authorize" => self.authorize(first),
            "updates:check" => {
                let kind = updates::install_kind(self.places.packaged);
                let found = updates::check(&self.places.version, self.load().key("proxyUrl").text(), kind)?;
                let ready = updates::can_install(&found, kind);
                Ok(merge(&found, json!({ "installKind": if ready { kind } else { "" }, "backgroundInstall": ready })))
            }
            "updates:open" => self.open_update(first.text()),
            "updates:open-link" => self.link(&note_link(first.text())?),
            "windows:firewall-helper" => network::allow_firewall().map(|()| Value::Null),
            "windows:network-status" => network::status(first),
            "windows:adapter-properties" | "windows:set-network-profile" => {
                self.stable_network()?;
                if self.transferring() || self.editor.running() {
                    bail!("Finish the active transfer or save operation before changing network settings.");
                }
                let _changing = self.begin("network", "Wait for the network settings change to finish.")?;
                if command == "windows:adapter-properties" { network::open_adapters(first, arg(1)) } else { network::set_profile(first, arg(1), arg(2)) }
            }
            "support:links" => Ok(project::support_links()),
            "support:open" => self.link(project::support_link(first.text()).ok_or_else(|| Error::new("Unknown support link"))?),
            "help:open-issues" => self.link(project::NEW_ISSUE),
            "help:error-lookup" => self.link(&error_page(first.text())?),
            "help:bug-summary" => Ok(report::summary(&self.about_app(), first).into()),
            "help:bug-report" => self.bug_report(first.text(), arg(1)),
            // ---- Network ----
            "network:check" => self.network_check(first),
            "network:repair" => {
                network::repair(&self.load())?;
                self.say("[network] Network repaired: Private network, firewall rule for the PS5, old or blocking rules removed.");
                Ok(true.into())
            }
            "network:open-settings" => match network::settings_page(first.text()) {
                Some(page) => self.host.open_link(page).map(|()| true.into()),
                None => Ok(false.into()),
            },
            "local-oracle:test" => {
                self.idle()?;
                let result = self.helper.check_oracle(first.text())?;
                let steps: Vec<String> = list(&result["steps"]).iter().map(|step| format!("{} {}", step["id"].text(), step["state"].text())).collect();
                self.say(&format!("[local] Jailbroken PS5 test: {}", steps.join(", ")));
                Ok(result)
            }
            // ---- GarlicSaves ----
            "garlic:cloud-list" => match crate::cloud::Client::new(&self.load()) {
                Some(client) => client.list(),
                None => Ok(Value::Null),
            },
            "garlic:status" => Ok(self.garlic_status(first.key("force") == &Value::Bool(true))),
            "garlic:status-watch" => Ok(self.watch_garlic(*first.key("on") == Value::Bool(true)).into()),
            "garlic:open-stats" => self.link(project::STATISTICS),
            "priority:status" => {
                let settings = self.load();
                Ok(garlic::with_cloud(garlic::read_account(&settings), || crate::cloud::Client::new(&settings).map(|client| client.list())))
            }
            "priority:open" => {
                let settings = self.load();
                let server = settings.key("serverUrl").text();
                self.host.priority_window(&garlic::priority_page(first.text(), server)?, server, settings.key("proxyUrl").text())?;
                Ok(json!({ "closed": true }))
            }
            "history:list" => Ok(self.watch.history.list().into()),
            "history:clear" => self.watch.history.clear().map(|()| true.into()),
            _ => unknown(command),
        }
    }

    fn link(&self, address: &str) -> Result {
        self.host.open_link(address).map(|()| Value::Null)
    }

    fn authorize(&self, options: &Value) -> Result {
        let _authorizing = self.begin("authorize", "Installation authorization is already in progress")?;
        let settings = self.settings.load()?;
        let given = |name: &str| if options.key(name).is_null() { settings[name].string() } else { options[name].string() };
        let (server, proxy) = (given("serverUrl"), crate::http::proxy_address(&given("proxyUrl"))?);
        let name = match settings["uploadDisplayName"].text() { "" => "GarlicTransfer installation", name => name };
        let result = garlic::authorize(&server, &proxy, name, |pending| {
            let event = |kind: &str| self.host.emit("device:event", merge(&json!({ "type": kind }), pending.clone()));
            event("pending");
            if self.host.open_link(pending["verificationUri"].text()).is_err() {
                event("browser-open-failed");
                self.say("[authorization] Could not open the default browser. Copy the authorization link into a browser to continue.");
            }
        })?;
        self.settings.change(merge(&result, json!({ "serverUrl": server, "proxyUrl": proxy })))?;
        Ok(json!({ "installationId": result["installationId"], "authorizedUser": result["authorizedUser"] }))
    }

    /// Installs the update this copy can install by itself, then closes: the
    /// app starts again. Otherwise its page opens.
    fn open_update(&self, address: &str) -> Result {
        if !updates::is_update_url(address) {
            bail!("Invalid update download URL");
        }
        let kind = updates::install_kind(self.places.packaged);
        if kind == "manual" {
            return self.link(address);
        }
        let _installing = self.begin("update", "An update is already in progress.")?;
        let busy = |_| Error::new("Finish the active save or transfer operation before updating.");
        self.idle().map_err(busy)?;
        let proxy = self.load().key("proxyUrl").string();
        let update = updates::check(&self.places.version, &proxy, kind)?;
        if update["downloadUrl"] != address {
            bail!("The available update changed. Check again.");
        }
        if !updates::can_install(&update, kind) {
            return self.link(address);
        }
        let file = updates::download(&update, &proxy, &self.temp.update_folder())?;
        self.idle().map_err(busy)?;
        updates::install(&file, kind)?;
        let host = self.host.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            host.quit();
        });
        Ok(json!({ "staged": true }))
    }

    fn network_check(&self, ps5: &Value) -> Result {
        let settings = self.load();
        let ps5 = console::ipv4(ps5.text().trim());
        let mut results = network::card_checks(&network::cards(), ps5);
        if let Some(host) = ps5 {
            let port = settings["discoveryPort"].string();
            let route = json!([{ "bind": "", "target": host.to_string() }]).to_string();
            let answered = self.discover(&["dt_discovery", "--routes", &route, "--port", &port]).is_ok_and(|found| !found.is_empty());
            results.push(network::reach_check(answered || network::ping(host), answered));
        }
        results.extend(network::system_checks());
        results.push(network::port_check(&settings, self.transferring()));
        results.push(network::ipv6_check());
        Ok(json!({ "platform": updates::System::current().id(), "steps": network::steps(&results), "results": results }))
    }

    // ---- GarlicSaves ----

    fn garlic_status(&self, force: bool) -> Value {
        let settings = self.load();
        let status = self.garlic.read(settings.key("serverUrl").text(), settings.key("proxyUrl").text(), force).unwrap_or_else(|error| json!({ "error": error.message }));
        if force {
            self.host.emit("garlic:status-update", json!({ "status": status, "checkedAt": files::iso_now() }));
        }
        status
    }

    /// Every five seconds while the interface shows the statistics.
    fn watch_garlic(&self, on: bool) -> bool {
        if self.watching_garlic.swap(on, Ordering::SeqCst) || !on {
            return on;
        }
        let app = self.arc();
        std::thread::spawn(move || {
            let Ok(_watching) = app.begin("garlic-watch", "") else { return };
            while app.watching_garlic.load(Ordering::SeqCst) {
                let failed = app.garlic_status(true).key("error").truthy();
                let pause = if failed { 15 } else if app.host.hidden() { 10 } else { 5 };
                for _ in 0..pause * 5 {
                    if app.watching_garlic.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        });
        true
    }

    // ---- Bug report ----

    fn about_app(&self) -> Value {
        json!({ "version": self.places.version, "packaged": self.places.packaged, "portable": updates::portable_file().is_some(), "engine": self.places.engine,
            "language": i18n::language(), "systemLanguages": self.places.languages })
    }

    fn bug_report(&self, log: &str, problem: &Value) -> Result {
        let name = format!("GarlicTransfer-bug-report-{}.zip", files::iso_now()[..16].replace([':', 'T'], "-"));
        let Some(target) = self.pick_save(&files::text(self.places.downloads.join(name)), Some(("ZIP", "zip"))) else { return Ok(Value::Null) };
        let settings = self.load();
        let python = crate::process::run(crate::process::command(self.python.program()).arg("--version"), Duration::from_secs(5));
        let garlic = if settings.key("useRemoteOracle").truthy() { self.garlic_status(false) } else { Value::Null };
        let start = log.len().saturating_sub(2_000_000);
        let start = (start..=log.len()).find(|at| log.is_char_boundary(*at)).unwrap_or(0);
        let data = report::Report {
            app: self.about_app(), settings: &settings, log: &log[start..], problem, garlic,
            python: python.map(|output| String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).trim().to_string()).unwrap_or_else(|error| format!("not found ({error})")),
        }.zip()?;
        std::fs::write(&target, &data)?;
        self.host.show_in_folder(&target);
        Ok(json!({ "name": files::name_of(&target), "bytes": data.len() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_known_pages() {
        assert_eq!(error_page("ce-112025-1").unwrap(), "https://garlicsaves.com/tools/error-lookup?q=CE-112025-1&platform=all");
        assert!(error_page("CE-1&x=2").is_err());
        assert!(note_link("https://github.com/earthonion/GarlicTransfer").is_ok());
        for wrong in ["http://github.com/a", "https://me@github.com/a", "https://github.com.evil.org/a", "nothing"] {
            assert!(note_link(wrong).is_err(), "{wrong}");
        }
    }
}
