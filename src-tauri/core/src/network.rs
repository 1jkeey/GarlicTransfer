//! "The PS5 is not found?": what can stop the PS5 and this PC from talking,
//! and on Windows the repair of the firewall and of the network profile.
use crate::console;
use crate::error::{Error, Result};
use crate::files;
use crate::js::{list, Js};
use crate::process::{command, run};
use crate::settings::Settings;
use crate::{bail};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::sync::OnceLock;
use std::time::Duration;

const RULE: &str = "GarlicTransfer - PS5 Data Transfer";

/// A sentence and its values, so the interface can translate it: "{}" marks
/// the place of each value.
#[derive(Clone, Default)]
pub struct Text(String, Vec<String>);

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self(text.into(), Vec::new())
    }
}

fn tx(text: &str, values: &[String]) -> Text {
    Text(text.into(), values.to_vec())
}

impl Text {
    fn english(&self) -> String {
        let mut values = self.1.iter();
        self.0.split("{}").enumerate().map(|(index, part)| {
            if index == 0 { part.to_string() } else { format!("{}{part}", values.next().map_or("", String::as_str)) }
        }).collect()
    }

    fn put(&self, item: &mut Value, name: &str) {
        item[name] = self.english().into();
        if !self.1.is_empty() {
            item[format!("{name}Text")] = json!({ "parts": self.0.split("{}").collect::<Vec<_>>(), "values": self.1 });
        }
    }
}

fn check(id: &str, state: &str, title: impl Into<Text>, detail: impl Into<Text>, fix: &str) -> Value {
    let mut item = json!({ "id": id, "state": state });
    title.into().put(&mut item, "title");
    detail.into().put(&mut item, "detail");
    if !fix.is_empty() {
        item["fix"] = fix.into();
    }
    item
}

#[derive(Clone)]
pub struct Card { name: String, address: IpAddr, mask: Ipv4Addr, virtual_card: bool }

fn is_virtual(name: &str) -> bool {
    static NAMES: OnceLock<regex::Regex> = OnceLock::new();
    NAMES.get_or_init(|| regex::Regex::new(r"(?i)(vEthernet|Hyper-V|VirtualBox|VMware|VMnet|WSL|Tailscale|ZeroTier|WireGuard|OpenVPN|NordLynx|ProtonVPN|Mullvad|Hamachi|TAP-|\btap\d|\btun\d|utun|docker|br-|virbr|vboxnet|ham\d)").unwrap()).is_match(name)
}

pub fn cards() -> Vec<Card> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|card| !card.is_loopback()).filter_map(|card| {
        let mask = match &card.addr { if_addrs::IfAddr::V4(address) => address.netmask, _ => Ipv4Addr::BROADCAST };
        let link_local = matches!(card.ip(), IpAddr::V6(address) if address.segments()[0] & 0xffc0 == 0xfe80);
        (!link_local).then(|| Card { virtual_card: is_virtual(&card.name), address: card.ip(), mask, name: card.name.clone() })
    }).collect()
}

fn network(address: Ipv4Addr, mask: Ipv4Addr) -> u32 {
    u32::from(address) & u32::from(mask)
}

pub fn card_checks(cards: &[Card], ps5: Option<Ipv4Addr>) -> Vec<Value> {
    let v4: Vec<(&Card, Ipv4Addr)> = cards.iter().filter_map(|card| match card.address {
        IpAddr::V4(address) if !address.is_link_local() => Some((card, address)),
        _ => None,
    }).collect();
    if v4.is_empty() {
        return vec![if cards.iter().any(|card| card.address.is_ipv6()) {
            check("ipv4", "fail", "This PC has no IPv4 address", "The PS5 is found over IPv4. Connect to your home router (Wi-Fi or cable) so it gives this PC an IPv4 address.", "")
        } else {
            check("ipv4", "fail", "This PC is not on a network", "Connect this PC to the same router as the PS5.", "")
        }];
    }
    let mut results = Vec::new();
    if v4.iter().any(|(_, address)| address.octets()[..3] == [100, 115, 92]) {
        results.push(check("chromeos", "fail", "Linux on a Chromebook cannot see the PS5",
            "ChromeOS runs Linux apps behind its own address (100.115.92.x): the search does not reach the home network and the PS5 cannot connect back. Try Settings → Developers → Linux → Port forwarding for TCP 1004, TCP 1005 and UDP 1006; otherwise use a Windows PC or a Mac.", ""));
    }
    let virtual_names: Vec<&str> = v4.iter().filter(|(card, _)| card.virtual_card).map(|(card, _)| card.name.as_str()).collect();
    if !virtual_names.is_empty() {
        results.push(check("virtual", "warn", tx("VPN or virtual network card active: {}", &[virtual_names.join(", ")]),
            "A VPN, a virtual machine or WSL card can take the search or the PS5 connection. Turn the VPN off during transfers; virtual machine cards are usually fine if the real card is on the PS5 network.", ""));
    }
    let real: Vec<_> = v4.iter().filter(|(card, _)| !card.virtual_card).collect();
    let mut subnets: Vec<u32> = real.iter().map(|(card, address)| network(*address, card.mask)).collect();
    subnets.sort_unstable();
    subnets.dedup();
    if subnets.len() > 1 {
        let names: Vec<String> = real.iter().map(|(card, address)| format!("{} ({address})", card.name)).collect();
        results.push(check("cards", "warn", "This PC is on several networks at once",
            tx("{}. Keep only the card on the PS5's router connected (for example, unplug the cable or turn Wi-Fi off).", &[names.join(", ")]), ""));
    } else if let Some((card, address)) = real.first() {
        results.push(check("cards", "ok", tx("Network card: {} ({})", &[card.name.clone(), address.to_string()]), "", ""));
    }
    if let Some(ps5) = ps5 {
        let same = |(card, address): &&(&Card, Ipv4Addr)| network(*address, card.mask) == network(ps5, card.mask);
        let found = real.iter().copied().find(same).or_else(|| v4.iter().find(same));
        results.push(match found {
            Some((card, _)) => check("subnet", "ok", tx("The PS5 ({}) is on the same network as {}", &[ps5.to_string(), card.name.clone()]), "", ""),
            None => check("subnet", "fail", tx("The PS5 ({}) is on another network than this PC", &[ps5.to_string()]),
                "They must use the same router. A guest Wi-Fi, a second router or a mesh in \"router\" mode puts them on different networks.", ""),
        });
    }
    results
}

pub fn ping(host: Ipv4Addr) -> bool {
    let host = host.to_string();
    let mut program = command(if cfg!(windows) { "ping.exe" } else { "ping" });
    program.args(if cfg!(windows) { ["-n", "1", "-w", "1500", &host] } else { ["-c", "1", "-W", "2", &host] });
    run(&mut program, Duration::from_secs(5)).is_ok_and(|output| output.status.success())
}

pub fn reach_check(pinged: bool, answered: bool) -> Value {
    if answered {
        check("reach", "ok", "The PS5 answers the search at its address", "", "")
    } else if pinged {
        check("reach", "fail", "The PS5 answers a ping but not the app",
            "This is the firewall of this PC: allow the app (Repair the network below on Windows), and make sure the PS5 is on its home screen, not in rest mode.", "repair")
    } else {
        check("reach", "fail", "The PS5 does not answer at this address",
            "Check its IP in PS5 Settings → Network → View Connection Status. On the same network, no answer usually means a guest Wi-Fi or \"AP/client isolation\" on the router: connect both to the main network, the PS5 by cable if you can.", "")
    }
}

fn windows_checks(data: &Value, exists: &dyn Fn(&str) -> bool) -> Vec<Value> {
    // Data Transfer listens from python.exe, inside the folder of the app.
    let rules: Vec<&Value> = list(data.key("rules")).iter().filter(|rule| {
        let program = rule.key("program").text().to_lowercase();
        program.contains("garlic") && program.ends_with("python.exe")
    }).collect();
    let on = |rule: &Value, action: &str| rule.key("action") == action && rule.key("enabled") == "True";
    let blocked = rules.iter().filter(|rule| on(rule, "Block")).count();
    let stale = rules.iter().filter(|rule| !exists(rule.key("program").text())).count();
    let mut results = Vec::new();
    if blocked > 0 {
        results.push(check("blocked", "fail", tx("Windows blocks the app (block rules: {})", &[blocked.to_string()]),
            "Someone clicked Cancel in the Windows firewall window: the PS5 cannot reach the app. Repair the network removes these block rules.", "repair"));
    }
    if data.key("portRule").truthy() {
        results.push(check("firewall", "ok", "The app's firewall rule is in place (TCP 1004-1005, UDP 1006)", "", ""));
    } else if rules.iter().any(|rule| on(rule, "Allow") && exists(rule["program"].text())) {
        results.push(check("firewall", "ok", "Windows allows this copy of the app", "", ""));
    } else {
        results.push(check("firewall", "warn", "No firewall rule lets the PS5 reach this copy of the app",
            "Windows asks once per folder, and a portable exe unpacks to a new folder at every version. Repair the network adds one rule by port that stays valid.", "repair"));
    }
    if stale > 0 {
        results.push(check("stale", "info", tx("Old firewall rules for folders that no longer exist: {}", &[stale.to_string()]),
            "Left by earlier portable versions. Repair the network removes them.", "repair"));
    }
    let profiles = list(data.key("profiles"));
    let public: Vec<&str> = profiles.iter().filter(|profile| profile.key("category") == "Public").map(|profile| profile.key("alias").text()).collect();
    if !public.is_empty() {
        results.push(check("profile", "warn", tx("Network \"{}\" is set to Public", &[public.join(", ")]),
            "Works when the app is allowed on Public networks, but Private is the usual choice at home. Repair the network sets it to Private.", "repair"));
    } else if !profiles.is_empty() {
        results.push(check("profile", "ok", "The network is set to Private", "", ""));
    }
    results
}

pub fn system_checks() -> Vec<Value> {
    if cfg!(windows) {
        let read = powershell(&include_str!("../data/network_read.ps1").replace("@RULE@", RULE), Some(30))
            .and_then(|text| Ok(serde_json::from_str::<Value>(&text)?));
        return match read {
            Ok(data) => windows_checks(&data, &|program| std::path::Path::new(program).exists()),
            Err(error) => vec![check("system", "info", "The firewall could not be read", error.message.as_str(), "")],
        };
    }
    if cfg!(target_os = "macos") {
        let state = run(command("/usr/libexec/ApplicationFirewall/socketfilterfw").arg("--getglobalstate"), Duration::from_secs(5))
            .map(|output| String::from_utf8_lossy(&output.stdout).to_lowercase()).unwrap_or_default();
        let on = ["enabled", "state = 1", "state = 2"].iter().any(|word| state.contains(word));
        return vec![
            check("mac-local", "info", "macOS 15 and later: allow Local Network",
                "System Settings → Privacy & Security → Local Network → turn GarlicTransfer on. Without it macOS hides the PS5 from the app.", ""),
            if on { check("mac-firewall", "info", "The macOS firewall is on",
                "If macOS asked whether to accept incoming connections for GarlicTransfer or python3, answer Allow. System Settings → Network → Firewall → Options shows the choice.", "") }
            else { check("mac-firewall", "ok", "The macOS firewall is off", "", "") },
        ];
    }
    let active = |name: &str| run(command("systemctl").args(["is-active", name]), Duration::from_secs(4))
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "active");
    vec![if active("ufw") {
        check("linux-firewall", "warn", "The ufw firewall is active", "Open the app's ports: sudo ufw allow 1004:1005/tcp && sudo ufw allow 1006/udp", "")
    } else if active("firewalld") {
        check("linux-firewall", "warn", "The firewalld firewall is active",
            "Open the app's ports: sudo firewall-cmd --add-port=1004-1005/tcp --add-port=1006/udp --permanent && sudo firewall-cmd --reload", "")
    } else {
        check("linux-firewall", "ok", "No ufw or firewalld firewall is active", "", "")
    }]
}

/// "free", "busy" or "denied"
fn port_state(port: u16, udp: bool) -> &'static str {
    let result = if udp { UdpSocket::bind(("0.0.0.0", port)).map(drop) } else { TcpListener::bind(("0.0.0.0", port)).map(drop) };
    match result.map_err(|error| crate::error::io_code(&error)) {
        Err("EADDRINUSE") => "busy",
        Err("EACCES") => "denied",
        _ => "free",
    }
}

pub fn port_check(settings: &Value, transfer_running: bool) -> Value {
    if transfer_running {
        return check("ports", "info", "Ports not checked: a transfer is running", "", "");
    }
    let ports = [("sourcePort", 1004, false), ("dataPort", 1005, false), ("discoveryPort", 1006, true)]
        .map(|(name, port, udp)| (Settings::port(settings, name, port), udp));
    ports_result(&ports.map(|(port, udp)| (format!("{} {port}", if udp { "UDP" } else { "TCP" }), port_state(port, udp))))
}

fn ports_result(ports: &[(String, &str)]) -> Value {
    let names = |state: &str| ports.iter().filter(|port| port.1 == state).map(|port| port.0.clone()).collect::<Vec<_>>().join(", ");
    if !names("busy").is_empty() {
        check("ports", "fail", tx("Another program uses {}", &[names("busy")]),
            "The PS5 can only reach one app on these ports. Close the official GarlicTransfer, a second copy of this app or the program that uses them, then check again.", "")
    } else if !names("denied").is_empty() {
        check("ports", "info", tx("{} need administrator rights", &[names("denied")]),
            "Ports under 1024 need them on this system: the app asks for them when a transfer starts.", "")
    } else {
        check("ports", "ok", tx("Ports free: {}", &[names("free")]), "", "")
    }
}

pub fn ipv6_check() -> Value {
    let mut names: Vec<String> = console::addresses().into_iter().filter(|(_, address, loopback)| {
        !loopback && matches!(address, IpAddr::V6(address) if address.segments()[0] & 0xffc0 == 0xfe80)
    }).map(|(name, ..)| name).collect();
    names.dedup();
    if names.is_empty() {
        return check("ipv6", "ok", "IPv6 not used: the app talks to the PS5 over IPv4", "", "");
    }
    check("ipv6", "ok", tx("Link-local IPv6 on: {}", &[names.join(", ")]), "Not a problem: the app talks to the PS5 over IPv4, whatever IPv6 does.", "")
}

/// The results grouped in five steps, each with what fixes it.
pub fn steps(results: &[Value]) -> Value {
    const STEPS: [(&str, &str, &[&str]); 5] = [
        ("network", "Same network as the PS5", &["ipv4", "chromeos", "cards", "subnet", "reach"]),
        ("firewall", "Firewall", &["blocked", "firewall", "stale", "profile", "mac-local", "mac-firewall", "linux-firewall", "system"]),
        ("ports", "Ports free", &["ports"]),
        ("ipv6", "IPv6 link-local", &["ipv6"]),
        ("vpn", "VPN and virtual cards", &["virtual"]),
    ];
    STEPS.iter().map(|(id, title, checks)| {
        let items: Vec<&Value> = results.iter().filter(|item| checks.contains(&item["id"].text())).collect();
        let worst = ["fail", "warn"].into_iter().find(|state| items.iter().any(|item| item["state"] == *state)).unwrap_or("ok");
        let state = if !items.is_empty() { worst } else if *id == "vpn" { "ok" } else { "skip" };
        let action = match *id {
            "firewall" if cfg!(windows) => if items.iter().any(|item| item.key("fix") == "repair" && item["state"] != "ok") { "repair" } else { "" },
            "firewall" if !["ok", "skip"].contains(&state) => "firewall-settings",
            "vpn" if state != "ok" => "vpn-settings",
            _ => "",
        };
        json!({ "id": id, "title": title, "state": state, "action": action, "items": items })
    }).collect()
}

/// The page of the system that fixes a step.
pub fn settings_page(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "vpn-settings" if cfg!(windows) => "ms-settings:network-vpn",
        "firewall-settings" if cfg!(windows) => "ms-settings:windowsdefender",
        "vpn-settings" if cfg!(target_os = "macos") => "x-apple.systempreferences:com.apple.NetworkExtensionSettingsUI",
        "firewall-settings" if cfg!(target_os = "macos") => "x-apple.systempreferences:com.apple.preference.security?Firewall",
        _ => return None,
    })
}

// ---- Windows: PowerShell ----

fn system32(path: &str) -> String {
    format!(r"{}\System32\{path}", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()))
}

fn encoded(script: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(script.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

const ROUTE_CHANGED: &str = "The adapter for this PS5 changed. Refresh the network status and try again.";
const PROFILE_CHANGED: &str = "The network profile changed. Refresh the network status and try again.";
const MANAGED: &str = "Windows manages this network profile. Only Public or Private networks can be changed here.";

fn powershell(script: &str, seconds: Option<u64>) -> Result<String> {
    if script.len() > 32000 {
        bail!("The Windows network command is too long. Open Windows network settings to make this change.");
    }
    let mut program = command(system32(r"WindowsPowerShell\v1.0\powershell.exe"));
    program.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script]);
    let output = run(&mut program, Duration::from_secs(seconds.unwrap_or(24 * 3600)))
        .map_err(|error| if error.kind() == std::io::ErrorKind::TimedOut { Error::new("Windows timed out checking the network adapter.") } else { error.into() })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(Error::new(match output.status.code() {
        Some(20) => ROUTE_CHANGED.into(),
        Some(21) => "Administrator approval was cancelled. Network settings were not changed.".into(),
        Some(22) => "Windows could not change these network settings. Check administrator access and Windows networking policy.".into(),
        Some(24) => MANAGED.into(),
        Some(26) => PROFILE_CHANGED.into(),
        _ if detail.is_empty() => "Windows PowerShell could not complete the network check.".into(),
        _ => detail,
    }))
}

/// Runs a script as administrator, after the Windows question.
fn elevate(script: &str) -> Result<()> {
    powershell(&include_str!("../data/network_elevate.ps1").replace("@ACTION@", &encoded(script)), None).map(drop)
}

pub fn repair(settings: &Value) -> Result<()> {
    if !cfg!(windows) {
        bail!("Repair is available on Windows. Follow the steps for your system.");
    }
    let (source, data, discovery) = (Settings::port(settings, "sourcePort", 1004), Settings::port(settings, "dataPort", 1005), Settings::port(settings, "discoveryPort", 1006));
    elevate(&include_str!("../data/network_repair.ps1").replace("@RULE@", RULE)
        .replace("@TCP@", &format!("{source},{data}")).replace("@UDP@", &discovery.to_string()))
}

fn ps5_address(host: &Value) -> Result<Ipv4Addr> {
    host.text().parse().map_err(|_| Error::new("Select a PS5 with a valid IPv4 address."))
}

fn adapter_script(host: &Value) -> Result<String> {
    if !cfg!(windows) {
        bail!("Adapter settings are available on Windows.");
    }
    let host = ps5_address(host)?;
    let script: Vec<&str> = include_str!("../data/windows_network.ps1").lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    Ok(format!("& {{\n{}\n}} -ConsoleAddress '{host}'", script.join("\n")))
}

fn adapter(script: &str) -> Result {
    let mut result: Value = serde_json::from_str(&powershell(script, Some(15))?)?;
    let guid = result.key("interfaceGuid").text().to_string();
    if guid.len() != 36 || result.key("interfaceIndex").as_u64().unwrap_or(0) == 0 {
        bail!("Windows returned incomplete network adapter information.");
    }
    if result.key("ipv6BindingAvailable").is_null() {
        result["ipv6BindingAvailable"] = true.into();
    }
    if result.key("ipv6SystemDisabled").is_null() {
        result["ipv6SystemDisabled"] = false.into();
    }
    Ok(result)
}

fn shown(mut status: Value) -> Value {
    if let Some(status) = status.as_object_mut() {
        status.shift_remove("interfaceGuid");
        status.shift_remove("profileName");
    }
    status
}

/// The network card used for this PS5.
pub fn status(host: &Value) -> Result {
    if !cfg!(target_os = "linux") {
        return adapter(&adapter_script(host)?).map(shown);
    }
    let host = ps5_address(host)?.to_string();
    let output = run(command("ip").args(["-j", "route", "get", &host]), Duration::from_secs(10))?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let route: Value = serde_json::from_slice(&output.stdout)?;
    let name = route.get(0).map_or("", |route| route.key("dev").text());
    if name.is_empty() {
        bail!("Linux could not identify the adapter used for this PS5.");
    }
    let off = |scope: &str| files::read_text(format!("/proc/sys/net/ipv6/conf/{scope}/disable_ipv6")).is_ok_and(|text| text.trim() == "1");
    let disabled = off("all") || off(name);
    let ipv6: Vec<IpAddr> = console::addresses().into_iter().filter(|(card, address, _)| card == name && address.is_ipv6()).map(|(_, address, _)| address).collect();
    let link_local = ipv6.iter().find(|address| address.to_string().starts_with("fe80:")).map(IpAddr::to_string);
    Ok(json!({ "interfaceIndex": 0, "interfaceGuid": "", "interfaceAlias": name, "profile": "Linux", "profileName": name,
        "ipv6Enabled": !ipv6.is_empty() && !disabled, "ipv6BindingAvailable": !ipv6.is_empty(), "ipv6SystemDisabled": disabled,
        "linkLocalAddress": link_local.unwrap_or_default() }))
}

fn card_index(index: &Value) -> Result<u64> {
    index.as_u64().filter(|index| (1..=0xffff_ffff).contains(index))
        .ok_or_else(|| Error::new("Refresh the network status before changing adapter settings."))
}

pub fn open_adapters(host: &Value, index: &Value) -> Result {
    let script = adapter_script(host)?;
    let mut alias = Value::from("");
    if !index.is_null() {
        let index = card_index(index)?;
        // The general Windows panel still opens when the check is blocked.
        if let Ok(card) = adapter(&script) {
            if card["interfaceIndex"] != index {
                bail!("{ROUTE_CHANGED}");
            }
            alias = card.key("interfaceAlias").clone();
        }
    }
    crate::process::detached(system32("control.exe").as_ref(), &[&system32("ncpa.cpl")])
        .map_err(|_| Error::new("Windows could not start Network Connections. Open Windows network settings manually."))?;
    Ok(json!({ "opened": "connections", "interfaceAlias": alias }))
}

pub fn set_profile(host: &Value, index: &Value, profile: &Value) -> Result {
    let index = card_index(index)?;
    let profile = profile.text();
    if !["Public", "Private"].contains(&profile) {
        bail!("Choose Public or Private for the network profile.");
    }
    let script = adapter_script(host)?;
    let before = adapter(&script)?;
    if before["interfaceIndex"] != index {
        bail!("{ROUTE_CHANGED}");
    }
    if !["Public", "Private"].contains(&before.key("profile").text()) {
        bail!("{MANAGED}");
    }
    if before["profile"] == profile {
        return Ok(shown(before));
    }
    let name = before.key("profileName").text().replace('\'', "''");
    elevate(&format!("{script} -NetworkCategory '{profile}' -ExpectedIndex {index} -ExpectedGuid '{}' -ExpectedProfileName '{name}'", before["interfaceGuid"].text()))?;
    let after = adapter(&script)?;
    if after["interfaceGuid"] != before["interfaceGuid"] || after["interfaceIndex"] != index {
        bail!("{ROUTE_CHANGED}");
    }
    if after.key("profileName") != before.key("profileName") {
        bail!("{PROFILE_CHANGED}");
    }
    if after.key("profile") != profile {
        bail!("Windows did not change the network profile. Check Windows networking policy.");
    }
    Ok(shown(after))
}

/// Firewall access while the app runs (windows_firewall.ps1 removes it after).
pub fn allow_firewall() -> Result<()> {
    use std::io::BufRead;
    static RUNNING: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
    if !cfg!(windows) {
        bail!("Firewall access is available on Windows.");
    }
    let mut running = RUNNING.lock().unwrap();
    if running.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None))) {
        return Ok(());
    }
    let script = format!("$appProcessId = {}\n{}", std::process::id(), include_str!("../data/windows_firewall.ps1"));
    let mut child = command(system32(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded(&script)])
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn()?;
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    if lines.any(|line| line.is_ok_and(|line| line.trim() == "READY")) {
        *running = Some(child);
        return Ok(());
    }
    let output = child.wait_with_output()?;
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
    bail!("{}", if detail.is_empty() { "Windows could not enable temporary firewall access." } else { &detail });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, address: &str) -> Card {
        Card { name: name.into(), address: address.parse().unwrap(), mask: Ipv4Addr::new(255, 255, 255, 0), virtual_card: is_virtual(name) }
    }

    fn states(results: &[Value]) -> Vec<(String, String)> {
        results.iter().map(|item| (item["id"].string(), item["state"].string())).collect()
    }

    #[test]
    fn compares_the_networks() {
        let cards = [card("Ethernet", "192.168.1.20"), card("VMware 1", "192.168.56.1")];
        let results = card_checks(&cards, "192.168.1.30".parse().ok());
        assert_eq!(states(&results), [("virtual".into(), "warn".into()), ("cards".into(), "ok".into()), ("subnet".to_string(), "ok".to_string())]);
        assert_eq!(results[1]["title"], "Network card: Ethernet (192.168.1.20)");
        assert_eq!(results[1]["titleText"], json!({ "parts": ["Network card: ", " (", ")"], "values": ["Ethernet", "192.168.1.20"] }));
        assert_eq!(card_checks(&cards, "10.0.0.2".parse().ok())[2]["state"], "fail");
        assert_eq!(card_checks(&[], None)[0]["title"], "This PC is not on a network");
        let steps = steps(&results);
        assert_eq!((&steps[0]["state"], &steps[4]["action"], &steps[1]["state"]), (&json!("ok"), &json!("vpn-settings"), &json!("skip")));
    }

    #[test]
    fn reads_the_windows_firewall() {
        let rule = |program: &str, action: &str| json!({ "program": program, "action": action, "enabled": "True" });
        let data = json!({ "rules": [rule(r"C:\Garlic\python\python.exe", "Block"), rule(r"C:\old garlic\python.exe", "Allow"), rule(r"C:\Python\python.exe", "Block")],
            "portRule": false, "profiles": [{ "alias": "Wi-Fi", "category": "Public" }] });
        let results = windows_checks(&data, &|program| program.starts_with(r"C:\Garlic"));
        assert_eq!(states(&results).iter().map(|item| item.0.as_str()).collect::<Vec<_>>(), ["blocked", "firewall", "stale", "profile"]);
        assert_eq!(results[3]["title"], "Network \"Wi-Fi\" is set to Public");
        assert_eq!(ports_result(&[("TCP 1004".into(), "free"), ("UDP 1006".into(), "busy")])["title"], "Another program uses UDP 1006");
    }
}
