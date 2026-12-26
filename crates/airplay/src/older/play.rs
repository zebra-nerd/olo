//! A film played on an older receiver by its address: told where it is
//! (`POST /play`), the receiver fetches it and plays it itself, and is
//! asked every second how it goes (`GET /playback-info`), there being
//! nothing it says by itself.

use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::Ordering::Relaxed,
        mpsc::{Receiver, channel},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use plist::Value;

use super::{BPLIST, Credentials, Link};
use crate::{
    pairing::{self, Closer},
    play::{Error, Options, Pauses, Play, Shared, State, What, kind_of, lists as pl, media, never_began, serve::Served},
};

/// How often it's asked how the film goes.
const EVERY: Duration = Duration::from_secs(1);
/// This near its end, a film that stops has ended.
const NEAR: f64 = 2.0;

/// Ask the receiver at `at` to play what is at `address`; again if it
/// answers that something went wrong in it (it sometimes does, and then
/// takes it).
pub(super) fn ask_to_play(link: &mut Link, address: &str) -> Result<(), Error> {
    let session = link.session.clone();
    let body = pl::write(&pl::dict([("Content-Location", Value::from(address)), ("Start-Position", Value::from(0.0)), ("X-Apple-Session-ID", Value::from(session))]));
    for last in [false, false, true] {
        match link.ask("POST", "/play", BPLIST, &body)?.status {
            500 if !last => std::thread::sleep(Duration::from_secs(1)),
            status if status >= 300 => return Err(Error::Refused("to play it", status)),
            _ => break,
        }
    }
    Ok(())
}

impl Pauses for Mutex<Link> {
    fn pause(&self, paused: bool) -> Result<(), Error> {
        let answer = self.lock().unwrap().ask("POST", &format!("/rate?value={:.6}", if paused { 0.0 } else { 1.0 }), "", &[])?;
        if answer.status < 300 { Ok(()) } else { Err(Error::Refused(if paused { "to pause" } else { "to go on" }, answer.status)) }
    }
}

/// Why nothing plays though it was taken. (AirScreen says it takes it
/// while a phone won't let it open its player: with the screen off, or
/// another app in front.)
pub(super) const NEVER_CAME: &str = "the receiver took it and never came for it (is its app open in front there, or is a firewall on this computer in its way?)";

/// How long the goodbye may take.
const GOODBYE: Duration = Duration::from_secs(2);

struct Session {
    closer: Option<Closer>,
    keep: Option<JoinHandle<()>>,
    /// Hears that the receiver has been told to stop.
    said: Receiver<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // (Said by who asks how it goes, once it has its answer; one
        // that doesn't come isn't waited for.)
        let _ = self.said.recv_timeout(GOODBYE);
        if let Some(closer) = &self.closer {
            closer.close();
        }
        if let Some(keep) = self.keep.take() {
            let _ = keep.join();
        }
    }
}

/// Ask the receiver at `at`, paired with (`credentials`), to play `what`.
/// As [`Play::begin`]: it returns when the receiver has taken the
/// request, and blocks till then: off a looper.
pub fn play(at: SocketAddr, credentials: &Credentials, what: &What, options: &Options) -> Result<Play, Error> {
    // What it is, before anything is said to anyone.
    let file = match what {
        What::File(path) => Some((path, media::kind_of_file(path, kind_of)?)),
        What::Address(a) if a.starts_with("http://") || a.starts_with("https://") => None,
        What::Address(a) => return Err(Error::Address(a.clone())),
    };
    let shared = Shared::new(options);
    let mut link = Link::proved(at, credentials, options.wait)?;
    shared.say(|| "connected, and each side proved".to_owned());
    let (address, served) = match (file, what) {
        (Some((path, kind)), _) => {
            let here = link.local().ok_or(Error::Unexpected("a connection without its ends"))?;
            let served = Served::start(path, kind, here.ip(), "").map_err(|e| Error::File(format!("the film couldn't be served: {e}")))?;
            (served.url.clone(), Some(served))
        }
        (None, What::Address(a)) => (a.clone(), None),
        (None, What::File(_)) => unreachable!("a file has its kind"),
    };
    ask_to_play(&mut link, &address)?;
    shared.say(|| "POST /play: taken".to_owned());
    let closer = link.closer();
    let link = Arc::new(Mutex::new(link));
    let (says, said) = channel();
    let mut session = Session { closer, keep: None, said };
    let came = served.as_ref().map(|s| Box::new(s.came()) as Box<dyn Fn() -> bool + Send>);
    let (theirs, with, options) = (shared.clone(), link.clone(), options.clone());
    let keeping = move || {
        keep(&theirs, &with, &options, came);
        let mut link = with.lock().unwrap();
        link.wait(GOODBYE);
        let answer = link.ask("POST", "/stop", "", &[]);
        theirs.say(|| format!("POST /stop: {}", answer.map_or_else(|e| e.to_string(), |a| a.status.to_string())));
        let _ = says.send(());
    };
    session.keep = Some(std::thread::Builder::new().name("airplay-keep".into()).spawn(keeping).map_err(|e| Error::Receiver(pairing::Error::Io(e.to_string())))?);
    Ok(Play::of(shared, link, Box::new(session), served))
}

/// The receiver asked how the film goes, until it's over or stopped.
fn keep(shared: &Shared, link: &Mutex<Link>, options: &Options, came: Option<Box<dyn Fn() -> bool + Send>>) {
    let begun = Instant::now();
    let mut from = (options.from > 0.0).then_some(options.from);
    while shared.sleeps(options.feedback.min(EVERY)) {
        let mut link = link.lock().unwrap();
        if shared.stopping() {
            return;
        }
        let asked = how(shared, &mut link, &mut from);
        // (Let go before it's said: who hears that it's over may drop the
        // play at once, and its goodbye needs the connection.)
        drop(link);
        match asked {
            Ok(None) => {}
            Ok(Some((state, why))) => return shared.over(state, why),
            Err(_) if shared.stopping() => return,
            Err(e) => return shared.over(State::Left, Some(format!("the session was lost: {e}"))),
        }
        if !shared.started.load(Relaxed) && begun.elapsed() >= options.start {
            let why = match came.as_ref().map(|came| came()) {
                Some(false) => NEVER_CAME,
                came => never_began(came),
            };
            return shared.over(State::Failed, Some(why.to_owned()));
        }
    }
}

/// How it goes, asked once; how it ended, if it has. `from`: where it's
/// to begin, till it has been sent there. (Where `/play` takes it from is
/// a share of a length nobody knows yet, so it's sent there once it
/// plays.)
fn how(shared: &Shared, link: &mut Link, from: &mut Option<f64>) -> Result<Option<(State, Option<String>)>, pairing::Error> {
    let answer = link.ask("GET", "/playback-info", "", &[])?;
    if answer.status >= 300 {
        return Ok(Some((State::Failed, Some(format!("the receiver doesn't say how the play goes ({})", answer.status)))));
    }
    let info = pl::read(&answer.body);
    let get = |key: &str| info.as_ref().and_then(|i| pl::at(i, &[key])).and_then(pl::seconds);
    if let Some(error) = info.as_ref().and_then(|i| pl::at(i, &["error"])) {
        return Ok(Some((State::Failed, Some(format!("the receiver's player gave an error ({})", pl::line(error))))));
    }
    // (It says how long the film is only while it has one.)
    let Some(duration) = get("duration").filter(|d| *d > 0.0) else {
        if !shared.started.load(Relaxed) {
            return Ok(None);
        }
        let ended = near_its_end(shared);
        return Ok(Some((if ended { State::Ended } else { State::Left }, (!ended).then(|| "it was stopped at the receiver".to_owned()))));
    };
    if let Some(at) = from.take() {
        link.ask("POST", &format!("/scrub?position={at:.6}"), "", &[])?;
        return Ok(None);
    }
    shared.started.store(true, Relaxed);
    let (at, rate) = (get("position").unwrap_or(0.0), get("rate").unwrap_or(1.0));
    // (AirScreen stays at the end of a film it has played, and says that
    // it's playing.)
    if at >= duration && rate > 0.0 {
        return Ok(Some((State::Ended, None)));
    }
    shared.learnt(at, duration, rate);
    Ok(None)
}

fn near_its_end(shared: &Shared) -> bool {
    let now = shared.now();
    now.position_now().zip(now.duration).is_some_and(|(at, all)| at >= all - NEAR)
}

#[cfg(test)]
mod tests {
    use super::{super::fake, *};
    use crate::play::Now;

    fn film() -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir_in("/var/tmp").unwrap();
        let mut bytes = b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2avc1mp41".to_vec();
        bytes.extend((0..40_000u32).map(|i| (i % 253) as u8));
        let path = dir.path().join("A film.mp4");
        std::fs::write(&path, &bytes).unwrap();
        (dir, path, bytes)
    }

    fn quick() -> Options {
        Options { wait: Duration::from_secs(5), feedback: Duration::from_millis(20), start: Duration::from_secs(3), ..Options::default() }
    }

    fn until(play: &Play, is: impl Fn(&Now) -> bool) -> Now {
        let mut now = play.now();
        while !is(&now) {
            assert!(!now.state.over(), "{now:?}");
            let next = play.next(&now, Some(Duration::from_secs(5)));
            assert_ne!(next, now, "nothing came of it");
            now = next;
        }
        now
    }

    #[test]
    fn a_film_played_to_its_end() {
        let (tv, at, credentials) = fake::paired("1234");
        (tv.lock().unwrap().film, tv.lock().unwrap().speed) = (100.0, 200.0);
        let (_dir, path, bytes) = film();
        let play = play(at, &credentials, &What::File(path), &quick()).unwrap();
        let playing = until(&play, |n| n.state == State::Playing);
        assert_eq!(playing.duration, Some(100.0));
        assert_eq!(until(&play, |n| n.state.over()).state, State::Ended);
        drop(play);
        let tv = tv.lock().unwrap();
        assert_eq!((tv.fetched[0].0.as_str(), &tv.fetched[0].1), ("film.mp4", &bytes));
        assert_eq!(tv.asked.last().map(String::as_str), Some("POST /stop"));
    }

    /// From a place in it; paused and gone on with; and stopped there
    /// when it's dropped, which takes the code it shows.
    #[test]
    fn from_a_place_paused_and_stopped() {
        let (tv, at, credentials) = fake::paired("1234");
        let (_dir, path, _) = film();
        let play = play(at, &credentials, &What::File(path), &Options { from: 90.0, ..quick() }).unwrap();
        until(&play, |n| n.state == State::Playing && n.position.is_some_and(|p| (90.0..120.0).contains(&p)));
        play.pause(true).unwrap();
        until(&play, |n| n.state == State::Paused);
        play.pause(false).unwrap();
        until(&play, |n| n.state == State::Playing);
        assert!(tv.lock().unwrap().playing);
        play.stop();
        let tv = tv.lock().unwrap();
        assert!(!tv.playing, "{:?}", tv.asked);
        assert_eq!(tv.asked.iter().filter(|a| a.starts_with("POST /scrub")).collect::<Vec<_>>(), ["POST /scrub?position=90.000000"]);
    }

    /// One that says it plays it and never comes for it, as an app that
    /// isn't in front does.
    #[test]
    fn one_that_never_comes() {
        let (tv, at, credentials) = fake::paired("1234");
        tv.lock().unwrap().fetches = false;
        let (_dir, path, _) = film();
        let play = play(at, &credentials, &What::File(path), &Options { start: Duration::from_millis(200), ..quick() }).unwrap();
        let over = play.next(&play.now(), Some(Duration::from_secs(5)));
        assert_eq!((over.state, over.why.as_deref()), (State::Failed, Some(NEVER_CAME)));
    }

    /// One that forgets the film once it has ended, as an Apple TV does:
    /// it has played to its end, and wasn't stopped.
    #[test]
    fn one_that_lets_go_at_the_end() {
        let (tv, at, credentials) = fake::paired("1234");
        tv.lock().unwrap().film = 91.0;
        let (_dir, path, _) = film();
        let play = play(at, &credentials, &What::File(path), &Options { from: 90.0, ..quick() }).unwrap();
        until(&play, |n| n.state == State::Playing && n.position.is_some_and(|p| p >= 90.0));
        tv.lock().unwrap().close();
        assert_eq!(until(&play, |n| n.state.over()).state, State::Ended);
    }

    /// Someone there closes the film in the middle of it.
    #[test]
    fn stopped_at_the_receiver() {
        let (tv, at, credentials) = fake::paired("1234");
        let (_dir, path, _) = film();
        let play = play(at, &credentials, &What::File(path), &quick()).unwrap();
        until(&play, |n| n.state == State::Playing);
        tv.lock().unwrap().close();
        let over = until(&play, |n| n.state.over());
        assert_eq!((over.state, over.why.as_deref()), (State::Left, Some("it was stopped at the receiver")));
    }
}
