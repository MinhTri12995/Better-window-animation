//! Wi-Fi networks in reach and paired Bluetooth devices, for the control center's lists.
use windows::{core::*, Devices::{Bluetooth::*, Enumeration::DeviceInformation}, Win32::{Foundation::*, NetworkManagement::WiFi::*}};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Net { pub name: String, pub bars: u8, pub locked: bool, pub on: bool, pub profile: String }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Device { pub name: String, pub kind: u8, pub on: bool }

struct Wlan { h: HANDLE, id: GUID }
impl Drop for Wlan { fn drop(&mut self) { unsafe { WlanCloseHandle(self.h, None); } } }

fn wlan() -> Option<Wlan> {
    unsafe {
        let (mut v, mut h, mut l) = (0, HANDLE::default(), std::ptr::null_mut());
        if WlanOpenHandle(2, None, &mut v, &mut h) != 0 { return None; }
        let mut w = Wlan { h, id: GUID::zeroed() };
        if WlanEnumInterfaces(h, None, &mut l) != 0 || l.is_null() { return None; }
        let some = (*l).dwNumberOfItems > 0;
        if some { w.id = (*l).InterfaceInfo[0].InterfaceGuid; }
        WlanFreeMemory(l as _);
        some.then_some(w)
    }
}

/// Asks the radio to look around; new networks turn up in `networks` some seconds later.
pub fn scan() { if let Some(w) = wlan() { unsafe { WlanScan(w.h, &w.id, None, None, None); } } }

/// One entry per name: a house with three routers is one network. None: Windows does not tell, for lack of location permission.
pub fn networks() -> Option<Vec<Net>> {
    let w = wlan()?;
    let mut out = vec![];
    unsafe {
        let mut l = std::ptr::null_mut();
        if WlanGetAvailableNetworkList(w.h, &w.id, 0, None, &mut l) != 0 || l.is_null() { return None; }
        for n in std::slice::from_raw_parts((&raw const (*l).Network) as *const WLAN_AVAILABLE_NETWORK, (*l).dwNumberOfItems as usize) {
            let name = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)]).trim().to_string();
            let end = n.strProfileName.iter().position(|&c| c == 0).unwrap_or(256);
            out.push(Net { name, bars: bars(n.wlanSignalQuality), locked: n.bSecurityEnabled.as_bool(), on: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0, profile: String::from_utf16_lossy(&n.strProfileName[..end]) });
        }
        WlanFreeMemory(l as _);
    }
    Some(tidy(out))
}
pub fn bars(quality: u32) -> u8 { match quality { 0..=25 => 1, 26..=50 => 2, 51..=75 => 3, _ => 4 } }

pub fn tidy(mut v: Vec<Net>) -> Vec<Net> {
    v.retain(|n| !n.name.is_empty());
    v.sort_by(|a, b| b.on.cmp(&a.on).then(b.profile.is_empty().cmp(&a.profile.is_empty()).reverse()).then(b.bars.cmp(&a.bars)).then(a.name.cmp(&b.name)));
    let mut seen = std::collections::HashSet::new();
    v.retain(|n| seen.insert(n.name.clone()));
    v
}

/// Joins a network this PC knows already. A new one needs a password, which only Windows' own window asks for.
pub fn join(profile: &str) -> bool {
    let Some(w) = wlan() else { return false };
    let p = crate::sys::wide(profile);
    let c = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(p.as_ptr()), pDot11Ssid: std::ptr::null_mut(), pDesiredBssidList: std::ptr::null_mut(), dot11BssType: dot11_BSS_type_infrastructure, dwFlags: 0 };
    unsafe { WlanConnect(w.h, &w.id, &c, None) == 0 }
}

pub fn devices() -> Vec<Device> {
    let find = |s: Result<HSTRING>| -> Vec<HSTRING> {
        s.and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)).and_then(|o| o.join()).map(|c| c.into_iter().filter_map(|d| d.Id().ok()).collect()).unwrap_or_default()
    };
    let mut v = vec![];
    for id in find(BluetoothDevice::GetDeviceSelectorFromPairingState(true)) {
        let Ok(d) = BluetoothDevice::FromIdAsync(&id).and_then(|o| o.join()) else { continue };
        let kind = d.ClassOfDevice().and_then(|c| c.MajorClass()).map_or(0, |c| match c { BluetoothMajorClass::AudioVideo => 1, BluetoothMajorClass::Phone => 2, BluetoothMajorClass::Peripheral => 3, BluetoothMajorClass::Computer => 4, _ => 0 });
        v.push(Device { name: d.Name().map(|n| n.to_string_lossy()).unwrap_or_default(), kind, on: d.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected) });
    }
    for id in find(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)) {
        let Ok(d) = BluetoothLEDevice::FromIdAsync(&id).and_then(|o| o.join()) else { continue };
        v.push(Device { name: d.Name().map(|n| n.to_string_lossy()).unwrap_or_default(), kind: 3, on: d.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected) });
    }
    v.retain(|d| !d.name.is_empty());
    v.sort_by(|a, b| b.on.cmp(&a.on).then(a.name.cmp(&b.name)));
    v.dedup_by(|a, b| a.name == b.name);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(name: &str, bars: u8, on: bool, profile: &str) -> Net { Net { name: name.into(), bars, locked: true, on, profile: profile.into() } }
    #[test]
    fn connected_first_then_known_then_strong_and_no_doubles() {
        let v = tidy(vec![n("far", 1, false, ""), n("near", 4, false, ""), n("home", 2, true, "home"), n("home", 4, false, "home"), n("work", 1, false, "work"), n("", 4, false, "")]);
        assert_eq!(v.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["home", "work", "near", "far"]);
        assert!(v[0].on);
    }
}
