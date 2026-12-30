//! Films a part of the screen as Windows puts it together, to see stutter instead of guessing at it.
//! film <seconds> <out dir> <x> <y> <w> <h>: writes `film.txt` (time in ms, gap, how much changed) and, with FILM_PICS=1, every frame as BMP.
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{Common::*, *}}, System::Performance::*, UI::HiDpi::*}};
const K: usize = 4;
fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<i32>().unwrap() as usize;
    let (secs, x, y, w, h) = (n(0) as f64, n(2), n(3), n(4), n(5));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (mut d, mut c) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c))?;
        let (d, c) = (d.unwrap(), c.unwrap());
        let out: IDXGIOutput1 = d.cast::<IDXGIDevice>()?.GetAdapter()?.EnumOutputs(0)?.cast()?;
        let dup = out.DuplicateOutput(&d)?;
        let mut st = None;
        let desc = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
        d.CreateTexture2D(&desc, None, Some(&mut st))?;
        let st = st.unwrap();
        let (mut f, mut now, mut t0) = (0i64, 0i64, 0i64);
        let _ = QueryPerformanceFrequency(&mut f);
        let _ = QueryPerformanceCounter(&mut t0);
        let ms = |t: i64| t as f64 * 1000.0 / f as f64;
        let mut film: Vec<(i64, u32, Vec<u8>)> = vec![];
        loop {
            let _ = QueryPerformanceCounter(&mut now);
            if ms(now - t0) > secs * 1000.0 { break; }
            let (mut i, mut r) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if dup.AcquireNextFrame(50, &mut i, &mut r).is_err() { continue; }
            if i.LastPresentTime != 0 {
                let t: ID3D11Texture2D = r.unwrap().cast()?;
                c.CopySubresourceRegion(&st, 0, 0, 0, 0, &t, 0, Some(&D3D11_BOX { left: x as u32, top: y as u32, front: 0, right: (x + w) as u32, bottom: (y + h) as u32, back: 1 }));
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                c.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                let mut p = Vec::with_capacity(w / K * (h / K) * 3);
                for yy in 0..h / K { let row = std::slice::from_raw_parts((m.pData as *const u8).add(yy * K * m.RowPitch as usize), w * 4); for xx in 0..w / K { p.extend(&row[xx * K * 4..xx * K * 4 + 3]); } }
                c.Unmap(&st, 0);
                film.push((i.LastPresentTime, i.AccumulatedFrames, p));
            }
            dup.ReleaseFrame()?;
        }
        let mut o = String::new();
        for (n, (t, acc, p)) in film.iter().enumerate() {
            let (gap, diff) = if n == 0 { (0.0, 0.0) } else { let q = &film[n - 1]; (ms(t - q.0), p.iter().zip(&q.2).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f64 / p.len() as f64) };
            o += &format!("{n} {:.1} {gap:.1} {acc} {diff:.2}\n", ms(*t));
            if std::env::var_os("FILM_PICS").is_some() { bmp(&format!("{}/{n:04}.bmp", a[1]), p, w / K, h / K); }
        }
        std::fs::write(format!("{}/film.txt", a[1]), o).unwrap();
    }
    Ok(())
}
fn bmp(f: &str, p: &[u8], w: usize, h: usize) {
    let pad = (4 - w * 3 % 4) % 4;
    let mut o = b"BM".to_vec();
    o.extend(((54 + (w * 3 + pad) * h) as u32).to_le_bytes()); o.extend([0; 4]); o.extend(54u32.to_le_bytes()); o.extend(40u32.to_le_bytes());
    o.extend((w as i32).to_le_bytes()); o.extend((-(h as i32)).to_le_bytes()); o.extend(1u16.to_le_bytes()); o.extend(24u16.to_le_bytes()); o.extend([0; 24]);
    for r in p.chunks_exact(w * 3) { o.extend(r); o.extend(vec![0; pad]); }
    std::fs::write(f, o).unwrap();
}
