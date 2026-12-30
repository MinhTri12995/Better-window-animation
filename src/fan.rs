//! How fast the fans turn and how warm it gets. Windows has no answer of its own, so every maker is asked in its own way,
//! only while the card is open, and only by reading. Who gives no number gets no tile.
use windows::{core::*, Win32::{Foundation::*, Storage::FileSystem::*, System::{Com::*, Performance::*, Variant::*, Wmi::*, IO::DeviceIoControl}}};

/// A name to show and turns per minute; 0 stands still.
pub type Fans = Vec<(String, u32)>;
/// What could be read; degrees are Celsius.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Air { pub fans: Fans, pub cpu: Option<u32>, pub gpu: Option<u32> }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way { Asus, Wmi(&'static str, &'static str, &'static str, &'static str) }
/// Laptops of ASUS, business machines of HP, Dell with its Command Monitor, and the two free tools that know most desktop boards.
const WAYS: [Way; 5] = [
    Way::Asus,
    Way::Wmi(r"root\HP\InstrumentedBIOS", "SELECT Name, CurrentReading, UnitModifier FROM HPBIOS_BIOSNumericSensor WHERE BaseUnits = 19", "SELECT Name, CurrentReading, UnitModifier FROM HPBIOS_BIOSNumericSensor WHERE BaseUnits = 2", "CurrentReading"),
    Way::Wmi(r"root\dcim\sysman", "SELECT Name, CurrentReading, UnitModifier FROM DCIM_NumericSensor WHERE BaseUnits = 19", "SELECT Name, CurrentReading, UnitModifier FROM DCIM_NumericSensor WHERE BaseUnits = 2", "CurrentReading"),
    Way::Wmi(r"root\LibreHardwareMonitor", "SELECT Name, Value FROM Sensor WHERE SensorType = 'Fan'", "SELECT Name, Value FROM Sensor WHERE SensorType = 'Temperature'", "Value"),
    Way::Wmi(r"root\OpenHardwareMonitor", "SELECT Name, Value FROM Sensor WHERE SensorType = 'Fan'", "SELECT Name, Value FROM Sensor WHERE SensorType = 'Temperature'", "Value"),
];

/// Remembers who answered. Lives on the thread that measures.
pub struct Reader { way: Option<Way>, wmi: Option<IWbemServices> }

impl Reader {
    pub fn find() -> (Reader, Air) {
        for w in WAYS {
            let mut r = Reader { way: Some(w), wmi: if let Way::Wmi(space, ..) = w { connect(space) } else { None } };
            let f = r.read();
            if !f.fans.is_empty() { return (r, f); }
        }
        let mut r = Reader { way: None, wmi: None };
        let f = r.read();
        (r, f)
    }
    pub fn read(&mut self) -> Air {
        let mut a = Air::default();
        match (self.way, &self.wmi) {
            (Some(Way::Asus), _) => a.fans = asus(),
            (Some(Way::Wmi(_, fans, heat, value)), Some(s)) => { a.fans = choose(query(s, fans, value)); if !a.fans.is_empty() { a.cpu = warmest(&query(s, heat, value)); } }
            _ => {}
        }
        if a.cpu.is_none() { a.cpu = zone(); }
        let (heat, turns) = card();
        a.gpu = heat;
        if let Some(t) = turns { if a.fans.len() < 2 && !a.fans.iter().any(|f| f.0 == "GPU") { a.fans.push(("GPU".into(), t)); } }
        a
    }
}

/// The two worth showing: those of the processor and the graphics card first, then those that turn.
fn choose(all: Vec<(String, f64)>) -> Fans {
    let mut v: Vec<(u8, String, u32)> = all.into_iter().filter(|f| (0.0..30_000.0).contains(&f.1)).map(|(n, v)| {
        let l = n.to_lowercase();
        let (rank, name) = if l.contains("cpu") || l.contains("processor") { (0, "CPU") } else if l.contains("gpu") || l.contains("video") { (1, "GPU") } else if v > 0.0 { (2, "") } else { (3, "") };
        (rank, name.to_string(), v.round() as u32)
    }).collect();
    v.sort_by_key(|f| f.0);
    v.truncate(2);
    v.into_iter().enumerate().map(|(i, (_, n, v))| (if n.is_empty() { format!("#{}", i + 1) } else { n }, v)).collect()
}

/// The warmest reading that carries the processor's name.
fn warmest(all: &[(String, f64)]) -> Option<u32> {
    all.iter().filter(|(n, v)| { let n = n.to_lowercase(); (n.contains("cpu") || n.contains("processor") || n.contains("tctl")) && !n.contains("distance") && (1.0..125.0).contains(v) }).map(|f| f.1.round() as u32).max()
}

/// Tenths of a kelvin to degrees. Boards without a real sensor report a fixed 25 to 30, which is no answer.
fn degrees(v: f64) -> Option<u32> { let c = v / 10.0 - 273.15; (31.0..125.0).contains(&c).then(|| c.round() as u32) }

/// The board's own thermal zone, as Windows counts it. No administrator needed.
fn zone() -> Option<u32> {
    unsafe {
        let mut q = Default::default();
        if PdhOpenQueryW(None, 0, &mut q) != 0 { return None; }
        let read = || {
            let mut c = Default::default();
            if PdhAddEnglishCounterW(q, w!(r"\Thermal Zone Information(*)\High Precision Temperature"), 0, &mut c) != 0 || PdhCollectQueryData(q) != 0 { return None; }
            let (mut size, mut n) = (0, 0);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None);
            if size == 0 { return None; }
            // the names follow the values in the same block, which has to be aligned for both
            let mut b = vec![0u64; size as usize / 8 + 1];
            let p = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(p)) != 0 { return None; }
            std::slice::from_raw_parts(p, n as usize).iter().filter_map(|i| degrees(i.FmtValue.Anonymous.doubleValue)).max()
        };
        let r = read();
        PdhCloseQuery(q);
        r
    }
}

#[repr(C)] #[derive(Clone, Copy, Default)] struct Adapter { h: u32, luid: [u32; 2], sources: u32, moves: i32 }
#[repr(C)] struct Adapters { n: u32, list: *mut Adapter }
#[repr(C)] struct Question { h: u32, kind: i32, data: *mut Perf, size: u32 }
#[repr(C)] #[derive(Default)] struct Perf { index: u32, clocks: [u64; 5], fan: u32, power: u32, heat: u32, state: u8 }
#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTEnumAdapters2(a: *mut Adapters) -> i32;
    fn D3DKMTQueryAdapterInfo(q: *const Question) -> i32;
    fn D3DKMTCloseAdapter(h: *const u32) -> i32;
}

/// Heat and fan of the graphics card, from where the Windows task manager has them. One that is off or built in says nothing.
fn card() -> (Option<u32>, Option<u32>) {
    let mut list = [Adapter::default(); 16];
    let mut a = Adapters { n: 16, list: list.as_mut_ptr() };
    let mut r = (None, None);
    unsafe {
        if D3DKMTEnumAdapters2(&mut a) < 0 { return r; }
        for d in &list[..a.n.min(16) as usize] {
            let mut p = Perf::default();
            if D3DKMTQueryAdapterInfo(&Question { h: d.h, kind: 62, data: &mut p, size: size_of::<Perf>() as u32 }) >= 0 {
                if (10..1250).contains(&p.heat) { r.0 = r.0.max(Some((p.heat + 5) / 10)); }
                if (1..30_000).contains(&p.fan) { r.1 = r.1.max(Some(p.fan)); }
            }
            D3DKMTCloseAdapter(&d.h);
        }
    }
    r
}

/// The ASUS laptop interface, the one its own software uses. "DSTS" only reads.
fn asus() -> Fans {
    let ask = |id: u32| unsafe {
        let h = CreateFileW(w!(r"\\.\ATKACPI"), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (q, mut a, mut n) = ([0x5354_5344u32, 8, id, 0], [0u32; 4], 0);
        let r = DeviceIoControl(h, 0x0022_240C, Some(q.as_ptr() as _), 16, Some(a.as_mut_ptr() as _), 16, Some(&mut n), None);
        let _ = CloseHandle(h);
        r.ok()?;
        turns(a[0])
    };
    [("CPU", 0x0011_0013), ("GPU", 0x0011_0014)].into_iter().filter_map(|(n, id)| Some((n.to_string(), ask(id)?))).collect()
}

/// Bit 16 says the fan exists, the low half counts hundreds of turns.
fn turns(v: u32) -> Option<u32> { (v >> 16 == 1 && v & 0xffff <= 150).then(|| (v & 0xffff) * 100) }

// the interface itself, not its IUnknown: that one has a proxy of its own
fn blanket(p: impl Param<IUnknown>) { unsafe { let _ = CoSetProxyBlanket(p, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE); } }

fn connect(space: &str) -> Option<IWbemServices> {
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = l.ConnectServer(&BSTR::from(space), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        blanket(&s);
        Some(s)
    }
}

fn query(s: &IWbemServices, ask: &str, value: &str) -> Vec<(String, f64)> {
    let mut v = vec![];
    unsafe {
        let Ok(e) = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(ask), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) else { return v };
        blanket(&e);
        // never waits longer than two seconds for one answer
        while v.len() < 32 {
            let (mut o, mut n) = ([None], 0);
            if e.Next(2000, &mut o, &mut n).is_err() || n == 0 { break; }
            let Some(o) = &o[0] else { break };
            let get = |k: &str| { let mut x = VARIANT::default(); o.Get(&HSTRING::from(k), 0, &mut x, None, None).ok()?; Some(x) };
            let num = |k: &str| get(k).and_then(|x| f64::try_from(&x).ok());
            if let Some(x) = num(value) { let name = get("Name").and_then(|n| BSTR::try_from(&n).ok()).and_then(|n| String::try_from(n).ok()).unwrap_or_default(); v.push((name, x * 10f64.powi(num("UnitModifier").unwrap_or(0.0f64).clamp(-6.0, 6.0) as i32))); }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_and_reads() {
        assert_eq!((turns(0x1_0019), turns(0x1_0000), turns(0), turns(0xffff_fffe)), (Some(2500), Some(0), None, None));
        let f = choose(vec![("Fan #3".into(), 0.0), ("Chassis".into(), 812.4), ("CPU Fan".into(), 1499.6), ("broken".into(), 65535.0)]);
        assert_eq!(f, [("CPU".to_string(), 1500), ("#2".to_string(), 812)]);
        assert!(choose(vec![]).is_empty());
        assert_eq!((degrees(3412.0), degrees(3010.0), degrees(0.0)), (Some(68), None, None));
        assert_eq!(warmest(&[("CPU Package".into(), 61.4), ("CPU Core #1 Distance to TjMax".into(), 90.0), ("GPU Core".into(), 70.0)]), Some(61));
        assert_eq!(warmest(&[]), None);
        assert_eq!(size_of::<Perf>(), 64);
    }
    /// The road to WMI itself, with something every Windows can answer.
    #[test]
    fn wmi_answers() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        assert!(connect(r"root\not there").is_none());
        let s = connect(r"root\cimv2").unwrap();
        let v = query(&s, "SELECT Name, NumberOfLogicalProcessors FROM Win32_ComputerSystem", "NumberOfLogicalProcessors");
        assert_eq!(v.len(), 1);
        assert!(v[0].1 >= 1.0 && !v[0].0.is_empty());
    }
}
