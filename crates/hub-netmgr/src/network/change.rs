//! How networks are described to NetworkManager.

use hub_core::{OwnAddress, Secret, WifiId, WifiSecurity};
use zbus::zvariant::Value;

use crate::bus::{Properties, value};

use super::seen::Settings;

/// Sets `name` to `to`. What cannot be sent is left as it is.
fn set<'a>(properties: &mut Properties, name: &str, to: impl Into<Value<'a>>) {
    if let Some(to) = value(to) {
        properties.insert(name.into(), to);
    }
}

/// A network that was not known before, only for `user`. It can be one that does not say its name,
/// or one without a password whose air others cannot read.
pub(super) fn new(
    id: &WifiId,
    password: Option<&Secret>,
    (hidden, is_enhanced): (bool, bool),
    user: Option<&str>,
) -> Settings {
    let mut settings = Settings::new();
    let connection = settings.entry("connection".into()).or_default();
    set(connection, "id", id.title());
    set(connection, "type", "802-11-wireless");
    if let Some(user) = user {
        set(connection, "permissions", vec![format!("user:{user}:")]);
    }
    let wireless = settings.entry("802-11-wireless".into()).or_default();
    set(wireless, "ssid", id.name.clone());
    set(wireless, "hidden", hidden);
    let key = match (id.security, password) {
        // Also for one that only has WPA3.
        (WifiSecurity::Password, _) => Some("wpa-psk"),
        _ if is_enhanced => Some("owe"),
        _ => None,
    };
    if let Some(key) = key {
        let security = settings.entry("802-11-wireless-security".into());
        set(security.or_default(), "key-mgmt", key);
    }
    if let Some(secret) = password {
        self::password(&mut settings, secret);
    }
    settings
}

pub(super) fn password(settings: &mut Settings, Secret(password): &Secret) {
    let security = settings.entry("802-11-wireless-security".into());
    set(security.or_default(), "psk", password.as_str());
}

pub(super) fn joins_itself(settings: &mut Settings, joins: bool) {
    let connection = settings.entry("connection".into()).or_default();
    set(connection, "autoconnect", joins);
}

/// Has it use this address, or the one that it gives.
pub(super) fn address(settings: &mut Settings, address: Option<&OwnAddress>) {
    let ipv4 = settings.entry("ipv4".into()).or_default();
    // Some are there twice, in the way of older versions.
    for old in ["addresses", "address-data", "gateway", "dns", "dns-data"] {
        ipv4.remove(old);
    }
    let Some(own) = address else {
        set(ipv4, "method", "auto");
        return;
    };
    let mut entry = Properties::new();
    set(&mut entry, "address", own.address.to_string());
    set(&mut entry, "prefix", u32::from(own.prefix));
    set(ipv4, "method", "manual");
    set(ipv4, "address-data", vec![entry]);
    if let Some(gateway) = own.gateway {
        set(ipv4, "gateway", gateway.to_string());
    }
    let dns: Vec<u32> = own
        .dns
        .iter()
        .map(|dns| u32::from_ne_bytes(dns.octets()))
        .collect();
    set(ipv4, "dns", dns);
}
