//! Listens for music. Windows tells when a song starts, changes or stops, so nothing here runs in between.
use crate::{control::Song, device, gfx::Image};
use std::{sync::mpsc::*, time::Duration};
use windows::{Foundation::TypedEventHandler, Media::Control::*, Win32::System::Com::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { Look, Prev, Play, Next, Stop }
type Session = GlobalSystemMediaTransportControlsSession;

/// The one that plays, else the one Windows would control.
fn pick(m: &GlobalSystemMediaTransportControlsSessionManager, all: &[Session]) -> Option<Session> {
    let now = m.GetCurrentSession().ok();
    if let Some(s) = now.as_ref().filter(|s| device::playing(s)) { return Some(s.clone()); }
    all.iter().find(|s| device::playing(s)).cloned().or(now)
}

pub fn run(tx: Sender<Ask>, rx: Receiver<Ask>, out: impl Fn(Option<Song>, Option<Option<Image>>)) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let Some(m) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok().and_then(|o| o.join().ok()) else { return };
    let (a, b) = (tx.clone(), tx.clone());
    let one = m.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Ask::Look); Ok(()) }));
    let two = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Ask::Look); Ok(()) }));
    let mut heard: Vec<(Session, Option<i64>, Option<i64>)> = vec![];
    let forget = |h: &mut Vec<(Session, Option<i64>, Option<i64>)>| for (s, a, b) in h.drain(..) {
        if let Some(t) = a { let _ = s.RemovePlaybackInfoChanged(t); }
        if let Some(t) = b { let _ = s.RemoveMediaPropertiesChanged(t); }
    };
    let (mut was, mut told) = (None, false);
    let _ = tx.send(Ask::Look);
    while let Ok(first) = rx.recv() {
        // a change comes as a handful of events; one look after the last is enough
        let mut asks = vec![first];
        if first == Ask::Look { std::thread::sleep(Duration::from_millis(120)); }
        asks.extend(rx.try_iter());
        if asks.contains(&Ask::Stop) { break; }
        let all: Vec<Session> = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
        if all.len() != heard.len() || all.iter().zip(&heard).any(|(a, b)| *a != b.0) {
            forget(&mut heard);
            for s in &all {
                let (a, b) = (tx.clone(), tx.clone());
                let x = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Ask::Look); Ok(()) })).ok();
                let y = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Ask::Look); Ok(()) })).ok();
                heard.push((s.clone(), x, y));
            }
        }
        let s = pick(&m, &all);
        if let Some(s) = &s {
            for a in asks {
                let _ = match a { Ask::Prev => s.TrySkipPreviousAsync(), Ask::Next => s.TrySkipNextAsync(), Ask::Play => s.TryTogglePlayPauseAsync(), _ => continue }.and_then(|o| o.join());
            }
        }
        let (song, cover) = device::song(s, &was);
        if !told || song != was || matches!(cover, Some(Some(_))) { told = true; was = song.clone(); out(song, cover); }
    }
    forget(&mut heard);
    if let Ok(t) = one { let _ = m.RemoveSessionsChanged(t); }
    if let Ok(t) = two { let _ = m.RemoveCurrentSessionChanged(t); }
}
