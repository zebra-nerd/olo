//! A screen shown live on an older receiver, as a film that's still being
//! made (HTTP Live Streaming, RFC 8216): the encoder's pictures and the
//! computer's sound go into segments of a second ([`super::ts`]), kept in
//! memory and served from here; the receiver is given the address of the
//! list of them, fetches it again every second and plays what's new.
//!
//! It's seconds behind: a player begins three segments from the end, and
//! a segment is whole before it's listed. Good for a film or a talk, too
//! late to work by.
//!
//! **Stopping it is this side's to do.** `POST /stop` sends AirScreen to
//! the end of a film, and what's live has none, so it goes on playing. So
//! the list is ended first, and that said once the receiver has it.

use std::{
    collections::VecDeque,
    io::Write as _,
    net::{SocketAddr, TcpStream},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use olo_video::aac::{self, Aac};

use super::{
    Credentials, Link,
    play::{NEVER_CAME, ask_to_play},
    ts::{self, TICKS},
};
use crate::{
    mirror::{Options, Screen, Shows, decibels, video},
    pairing::Closer,
    play::{
        Error, Trace,
        serve::{Asked, Gives, Served, plain},
    },
};

/// How long a segment is, at least: it's cut at the first key frame after.
const SEGMENT: Duration = Duration::from_secs(1);
/// The longest one is said to be, in whole seconds, as the list has it.
const LONGEST: u64 = 2;
/// The segments there are before it's asked for (a player begins three
/// from the end), listed, and kept for one that's late.
const FIRST: usize = 3;
const LISTED: usize = 6;
const KEPT: usize = 10;
/// How far behind that comes to, about.
const LEAD: Duration = Duration::from_secs(4);
/// A picture that hasn't changed is sent again this often: a segment has
/// to come of a still screen too.
const AGAIN: Duration = Duration::from_millis(250);
/// The receiver has gone when it hasn't come for the list this long.
const GONE: Duration = Duration::from_secs(12);
/// How long it has to begin, and to learn that the list has ended.
const BEGINS: Duration = Duration::from_secs(20);
const LEARNS: Duration = Duration::from_secs(3);

/// What every receiver from before AirPlay 2 decodes.
const LARGEST: (u32, u32) = (1920, 1080);
const FASTEST: u32 = 30;
const BITS: u32 = 8_000_000;

const RATE: u32 = 48_000;
/// An AAC frame's length in ticks.
const FRAME: u64 = aac::FRAME as u64 * TICKS / RATE as u64;
/// Sound this far from where it should be wasn't captured for a while.
const GAP: u64 = TICKS / 10;

const LIST: &str = "screen.m3u8";

struct Segment {
    number: u64,
    seconds: f64,
    bytes: Arc<Vec<u8>>,
}

/// What the receiver fetches.
#[derive(Default)]
struct Listed {
    segments: VecDeque<Segment>,
    next: u64,
    /// Nothing more comes, and the receiver has been told so.
    ended: bool,
    told: bool,
    /// When it last came for the list.
    came: Option<Instant>,
    /// Why the showing is over, once it is.
    over: Option<String>,
    /// This side is stopping it.
    stopping: bool,
}

impl Listed {
    fn add(&mut self, seconds: f64, bytes: Vec<u8>) {
        self.segments.push_back(Segment { number: self.next, seconds, bytes: Arc::new(bytes) });
        self.next += 1;
        while self.segments.len() > KEPT {
            self.segments.pop_front();
        }
    }

    fn text(&self) -> String {
        let listed = self.segments.iter().skip(self.segments.len().saturating_sub(LISTED));
        let first = listed.clone().next().map_or(0, |s| s.number);
        let mut out = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{LONGEST}\n#EXT-X-MEDIA-SEQUENCE:{first}\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        for s in listed {
            out.push_str(&format!("#EXTINF:{:.3},\n{}.ts\n", s.seconds, s.number));
        }
        if self.ended {
            out.push_str("#EXT-X-ENDLIST\n");
        }
        out
    }
}

struct Shared {
    listed: Mutex<Listed>,
    changed: Condvar,
    trace: Option<Trace>,
    on_end: Option<Arc<dyn Fn() + Send + Sync>>,
    /// [`GONE`], unless a test is in more of a hurry.
    gone: Duration,
}

impl Shared {
    fn say(&self, text: impl FnOnce() -> String) {
        if let Some(trace) = &self.trace {
            trace(&text());
        }
    }

    /// It's over, for this reason (the first said is kept).
    fn end(&self, why: String) {
        let mut listed = self.listed.lock().unwrap();
        if listed.over.is_some() || listed.stopping {
            return;
        }
        self.say(|| format!("ended: {why}"));
        listed.over = Some(why);
        drop(listed);
        self.changed.notify_all();
        if let Some(f) = &self.on_end {
            f();
        }
    }
}

impl Gives for Shared {
    fn give(&self, stream: &mut TcpStream, asked: &Asked) -> std::io::Result<u64> {
        if asked.method != "GET" && asked.method != "HEAD" {
            return plain(stream, "405 Method Not Allowed", "Allow: GET, HEAD\r\n");
        }
        let mut listed = self.listed.lock().unwrap();
        let mut ends = false;
        let (kind, bytes) = if asked.name == LIST {
            // (The watch is on its coming at all till now, then on its
            // coming again.)
            if listed.came.replace(Instant::now()).is_none() {
                self.changed.notify_all();
            }
            ends = listed.ended && asked.method == "GET";
            ("application/vnd.apple.mpegurl", Arc::new(listed.text().into_bytes()))
        } else {
            let number = asked.name.strip_suffix(".ts").and_then(|n| n.parse::<u64>().ok());
            let Some(segment) = listed.segments.iter().find(|s| Some(s.number) == number) else {
                drop(listed);
                return plain(stream, "404 Not Found", "");
            };
            ("video/mp2t", segment.bytes.clone())
        };
        drop(listed);
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n", bytes.len()).as_bytes())?;
        if asked.method == "HEAD" {
            return Ok(0);
        }
        stream.write_all(&bytes)?;
        if ends {
            self.listed.lock().unwrap().told = true;
            self.changed.notify_all();
        }
        Ok(bytes.len() as u64)
    }
}

/// The sound on its way to a segment.
struct Voice {
    encoder: Aac,
    /// When the next frame's first sample is heard, in ticks; None: none
    /// has come.
    next: Option<u64>,
    /// Samples (both channels') short of a frame.
    rest: Vec<i16>,
}

impl Voice {
    /// `samples`, first heard `at`, into `out`: silence where some are
    /// missing, those that come late left out.
    fn put(&mut self, mut samples: &[i16], at: u64, out: &mut ts::Stream) -> Result<(), String> {
        self.next.get_or_insert(at);
        let next = self.reaches();
        if at > next + GAP {
            self.quiet(at, out)?;
        } else if at + GAP < next {
            let late = (next - at) * u64::from(RATE) / TICKS;
            samples = samples.get(late as usize * 2..).unwrap_or_default();
        }
        self.frames(samples, out)
    }

    /// When what comes next is heard: after what's short of a frame.
    fn reaches(&self) -> u64 {
        self.next.unwrap_or(0) + self.rest.len() as u64 / 2 * TICKS / u64::from(RATE)
    }

    /// Silence up to `at`.
    fn quiet(&mut self, at: u64, out: &mut ts::Stream) -> Result<(), String> {
        let short = at.saturating_sub(self.reaches()) * u64::from(RATE) / TICKS;
        self.frames(&vec![0; short as usize * 2], out)
    }

    fn frames(&mut self, samples: &[i16], out: &mut ts::Stream) -> Result<(), String> {
        self.rest.extend(samples);
        let (mut frames, mut at) = (Vec::new(), None);
        let whole = self.rest.len() / (aac::FRAME * 2) * (aac::FRAME * 2);
        for frame in self.rest[..whole].chunks(aac::FRAME * 2) {
            let next = self.next.get_or_insert(0);
            // (What comes out is of a frame earlier by what the encoder
            // holds; from before the first picture, it's left out.)
            let heard = next.checked_sub(u64::from(self.encoder.delay) * TICKS / u64::from(RATE));
            *next += FRAME;
            if let (Some(frame), Some(heard)) = (self.encoder.encode(frame)?, heard) {
                at.get_or_insert(heard);
                frames.extend(ts::adts(&frame, RATE, 2));
            }
        }
        self.rest.drain(..whole);
        if let Some(at) = at {
            out.sound(&frames, at);
        }
        Ok(())
    }
}

/// The segment being made.
struct Making {
    out: ts::Stream,
    /// What stamps are counted from: the first picture.
    start: Option<Instant>,
    /// The stamps of the segment's first picture, and of the last.
    from: u64,
    last: u64,
    sets: (Vec<u8>, Vec<u8>),
    voice: Option<Voice>,
}

impl Making {
    /// When something captured then is shown; None: before the first
    /// picture.
    fn stamp(&self, captured: Instant) -> Option<u64> {
        captured.checked_duration_since(self.start?).map(|d| d.as_micros() as u64 * TICKS / 1_000_000)
    }

    /// A picture; the segment before it, if it's the first of another:
    /// how long that was, and its bytes.
    fn picture(&mut self, annex_b: &[u8], captured: Instant) -> Result<Option<(f64, Vec<u8>)>, String> {
        let mut key = false;
        let mut units = vec![0, 0, 0, 1, 9, 0xf0];
        for unit in video::units(annex_b) {
            match unit[0] & 0x1f {
                1..=5 => key |= unit[0] & 0x1f == 5,
                7 => self.sets.0 = unit.to_vec(),
                8 => self.sets.1 = unit.to_vec(),
                _ => {}
            }
        }
        let first = self.start.is_none();
        if first {
            // (Nothing is seen before a key frame.)
            if !key {
                return Ok(None);
            }
            self.start = Some(captured);
            self.out.tables();
        }
        // (Each is after the last, whatever the clock says.)
        let at = if first { 0 } else { self.stamp(captured).unwrap_or(0).max(self.last + 1) };
        let mut whole = None;
        if key && at >= self.from + SEGMENT.as_secs() * TICKS * 9 / 10 {
            if let Some(voice) = &mut self.voice {
                // (A computer that plays nothing sends no sound, and a
                // player waits for the sound it was told of.)
                voice.next.get_or_insert(self.from);
                voice.quiet(at.saturating_sub(2 * GAP), &mut self.out)?;
            }
            whole = Some(((at - self.from) as f64 / TICKS as f64, self.out.take()));
            (self.from, self.last) = (at, at);
            self.out.tables();
        }
        self.last = at;
        for unit in key.then_some([&self.sets.0, &self.sets.1]).into_iter().flatten().map(Vec::as_slice).chain(video::units(annex_b).into_iter().filter(|u| matches!(u[0] & 0x1f, 1..=5))) {
            units.extend([0, 0, 0, 1]);
            units.extend(unit);
        }
        self.out.picture(&units, key, at);
        Ok(whole)
    }

    /// Whether the segment is as long as one is to be.
    fn full(&self, now: Instant) -> bool {
        self.stamp(now).is_some_and(|at| at >= self.from + SEGMENT.as_secs() * TICKS)
    }
}

/// Samples as loud as a volume (0 to 1) has them at a receiver.
fn as_loud(samples: &[i16], volume: f32) -> Vec<i16> {
    let level = decibels(volume);
    let gain = if level <= -100.0 { 0.0 } else { 10f32.powf(level / 20.0) };
    samples.iter().map(|s| (f32::from(*s) * gain) as i16).collect()
}

/// A screen shown on a receiver from before AirPlay 2. Dropped, it's
/// stopped there.
pub struct Live {
    shared: Arc<Shared>,
    making: Mutex<Making>,
    volume: AtomicU32,
    link: Arc<Mutex<Link>>,
    closer: Option<Closer>,
    begins: Option<JoinHandle<()>>,
    /// Why there's no sound, where it was wanted.
    silent: Option<String>,
    // (After what uses it: the list is served to the last.)
    _served: Served,
}

impl Live {
    /// To the receiver at `at`, paired with (`credentials`). It returns
    /// once each side has proved itself, and blocks till then; the
    /// receiver is asked to play when there's something to.
    pub fn begin(at: SocketAddr, credentials: &Credentials, options: &Options) -> Result<Live, Error> {
        Live::begin_with(at, credentials, options, GONE)
    }

    fn begin_with(at: SocketAddr, credentials: &Credentials, options: &Options, gone: Duration) -> Result<Live, Error> {
        let link = Link::proved(at, credentials, options.wait)?;
        let here = link.local().ok_or(Error::Unexpected("a connection without its ends"))?;
        let shared = Arc::new(Shared { listed: Mutex::default(), changed: Condvar::new(), trace: options.trace.clone(), on_end: options.ended.clone(), gone });
        shared.say(|| "connected, and each side proved".to_owned());
        let served = Served::giving(here.ip(), LIST, shared.clone(), "").map_err(|e| Error::File(format!("the screen couldn't be served: {e}")))?;
        let (encoder, silent) = match options.sound.then(|| Aac::new(RATE, 2, aac::SOUND_BITRATE)) {
            Some(Ok(encoder)) => (Some(encoder), None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, None),
        };
        let voice = encoder.map(|encoder| Voice { encoder, next: None, rest: Vec::new() });
        let making = Making { out: ts::Stream::new(voice.is_some()), start: None, from: 0, last: 0, sets: Default::default(), voice };
        let closer = link.closer();
        let link = Arc::new(Mutex::new(link));
        let (theirs, with, url) = (shared.clone(), link.clone(), served.url.clone());
        let begins = std::thread::Builder::new().name("airplay-live".into()).spawn(move || watch(&theirs, &with, &url)).map_err(|e| Error::Receiver(crate::pairing::Error::Io(e.to_string())))?;
        Ok(Live { shared, making: Mutex::new(making), volume: AtomicU32::new(options.volume.to_bits()), link, closer, begins: Some(begins), silent, _served: served })
    }

    /// Why no sound goes, though it was asked for.
    pub fn silent(&self) -> Option<&str> {
        self.silent.as_deref()
    }
}

/// The receiver asked to play once there's enough to, and looked after
/// till it stops coming for more.
fn watch(shared: &Shared, link: &Mutex<Link>, url: &str) {
    let over = |l: &Listed| l.stopping || l.over.is_some();
    let listed = shared.changed.wait_while(shared.listed.lock().unwrap(), |l| !over(l) && l.segments.len() < FIRST).unwrap();
    if over(&listed) {
        return;
    }
    drop(listed);
    let asked = ask_to_play(&mut link.lock().unwrap(), url);
    match asked {
        Ok(()) => shared.say(|| "POST /play: taken".to_owned()),
        Err(e) => return shared.end(e.to_string()),
    }
    let begun = Instant::now();
    let mut listed = shared.listed.lock().unwrap();
    while !over(&listed) {
        let left = match listed.came {
            Some(came) => (came + shared.gone).saturating_duration_since(Instant::now()),
            None => (begun + BEGINS).saturating_duration_since(Instant::now()),
        };
        if left.is_zero() {
            let came = listed.came.is_some();
            drop(listed);
            return shared.end(if came { "it was stopped at the receiver" } else { NEVER_CAME }.to_owned());
        }
        listed = shared.changed.wait_timeout(listed, left).unwrap().0;
    }
}

impl Shows for Live {
    fn screen(&self) -> Screen {
        Screen { width: LARGEST.0, height: LARGEST.1, largest: LARGEST, fps: FASTEST, shape: None, bits: Some(BITS) }
    }

    fn lead(&self) -> Duration {
        LEAD
    }

    fn sounds(&self) -> Option<u32> {
        self.making.lock().unwrap().voice.as_ref().map(|_| RATE)
    }

    fn set_volume(&self, level: f32) {
        self.volume.store(level.to_bits(), Relaxed);
    }

    fn wants_key(&self) -> bool {
        self.making.lock().unwrap().full(Instant::now())
    }

    fn again(&self) -> Option<Duration> {
        Some(AGAIN)
    }

    fn show(&self, annex_b: &[u8], _key: bool, _size: (u32, u32), captured: Instant) -> Result<(), String> {
        if let Some(why) = self.ended() {
            return Err(why);
        }
        let whole = self.making.lock().unwrap().picture(annex_b, captured)?;
        if let Some((seconds, bytes)) = whole {
            self.shared.say(|| format!("a segment of {seconds:.2} s, {} KB", bytes.len() / 1000));
            self.shared.listed.lock().unwrap().add(seconds, bytes);
            self.shared.changed.notify_all();
        }
        Ok(())
    }

    fn sound(&self, samples: &[i16], captured: Instant) {
        // (These receivers have no volume of their own for a film: what
        // they're sent is as loud as it's to be.)
        let samples = as_loud(samples, f32::from_bits(self.volume.load(Relaxed)));
        let mut making = self.making.lock().unwrap();
        let Some(at) = making.stamp(captured) else { return };
        let Making { voice, out, .. } = &mut *making;
        let Some(put) = voice.as_mut().map(|v| v.put(&samples, at, out)) else { return };
        if let Err(why) = put {
            self.shared.say(|| format!("sound left out: {why}"));
        }
    }

    fn ended(&self) -> Option<String> {
        self.shared.listed.lock().unwrap().over.clone()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // The list ended, and the receiver given time to see it: only
        // then does it stop when it's told to.
        let mut listed = self.shared.listed.lock().unwrap();
        (listed.stopping, listed.ended) = (true, true);
        self.shared.changed.notify_all();
        if listed.came.is_some() && listed.over.is_none() {
            listed = self.shared.changed.wait_timeout_while(listed, LEARNS, |l| !l.told).unwrap().0;
        }
        let (came, told) = (listed.came.is_some(), listed.told);
        drop(listed);
        // (Its asking to play, if it's still being waited on, ends with
        // the connection.)
        if came && let Ok(mut link) = self.link.try_lock() {
            link.wait(Duration::from_secs(2));
            let said = link.ask("POST", "/stop", "", &[]);
            self.shared
                .say(|| format!("the list ended ({}), POST /stop: {}", if told { "and it knows" } else { "it didn't come to see" }, said.map_or_else(|e| e.to_string(), |a| a.status.to_string())));
        }
        if let Some(closer) = &self.closer {
            closer.close();
        }
        if let Some(begins) = self.begins.take() {
            let _ = begins.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::fake, *};

    fn options(sound: bool) -> Options {
        Options { sound, wait: Duration::from_secs(5), ..Options::default() }
    }

    /// A picture as an encoder writes one: a key frame with its sets, or
    /// one after it; told apart by its number.
    fn picture(n: u32, key: bool) -> Vec<u8> {
        let mut out = Vec::new();
        if key {
            out.extend([0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x28, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        }
        out.extend([0, 0, 0, 1, if key { 0x65 } else { 0x41 }]);
        out.extend(format!("picture {n} ").bytes());
        out.extend(std::iter::repeat_n(0xa5, 700));
        out
    }

    /// `seconds` of a screen, 25 pictures a second and a key frame each
    /// second, its sound beside it, all at once.
    fn shown(live: &Live, seconds: u32, sound: bool) {
        let start = Instant::now();
        for n in 0..=seconds * 25 {
            let captured = start + Duration::from_millis(u64::from(n) * 40);
            live.show(&picture(n, n % 25 == 0), n % 25 == 0, (1280, 720), captured).unwrap();
            if sound {
                live.sound(&[1000; 1920 * 2], captured);
            }
        }
    }

    fn wait_for(tv: &Mutex<fake::Tv>, is: impl Fn(&fake::Tv) -> bool) {
        let until = Instant::now() + Duration::from_secs(8);
        while !is(&tv.lock().unwrap()) {
            assert!(Instant::now() < until, "{:?} {}", tv.lock().unwrap().asked, tv.lock().unwrap().list);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// What a stream's packets of `pid` carry, each with its stamp.
    fn carried(ts: &[u8], pid: u16) -> Vec<(u64, Vec<u8>)> {
        let mut out: Vec<(u64, Vec<u8>)> = Vec::new();
        for p in ts.chunks(188) {
            assert_eq!(p[0], 0x47);
            if u16::from_be_bytes([p[1] & 0x1f, p[2]]) != pid {
                continue;
            }
            let from = if p[3] & 0x20 == 0 { 4 } else { 5 + usize::from(p[4]) };
            if p[1] & 0x40 == 0 {
                out.last_mut().expect("a beginning").1.extend(&p[from..]);
                continue;
            }
            let h = &p[from..];
            assert_eq!(h[..3], [0, 0, 1]);
            let at = u64::from(h[9] >> 1 & 7) << 30 | u64::from(h[10]) << 22 | u64::from(h[11] >> 1) << 15 | u64::from(h[12]) << 7 | u64::from(h[13] >> 1);
            out.push((at, h[14..].to_vec()));
        }
        out
    }

    /// The whole of it: nothing asked before there's something to play,
    /// every second fetched, each beginning with a key frame and what
    /// decodes it. **And it stops**: the receiver goes on with what's
    /// live whatever it's told, till the list ends.
    #[test]
    fn a_screen_shown_and_really_stopped() {
        let (tv, at, credentials) = fake::paired("1234");
        let live = Live::begin(at, &credentials, &options(false)).unwrap();
        assert_eq!(live.sounds(), None);
        shown(&live, 2, false);
        std::thread::sleep(Duration::from_millis(100));
        assert!(tv.lock().unwrap().asked.iter().all(|a| a != "POST /play"), "asked with two seconds of it");
        drop(live);
        assert!(!tv.lock().unwrap().playing);

        let live = Live::begin(at, &credentials, &options(false)).unwrap();
        shown(&live, 5, false);
        wait_for(&tv, |tv| tv.fetched.len() == 5);
        assert!(tv.lock().unwrap().playing && live.ended().is_none());
        drop(live);
        let tv = tv.lock().unwrap();
        assert!(!tv.playing, "it plays on");
        assert!(tv.list.ends_with("#EXT-X-ENDLIST\n"), "{}", tv.list);
        assert_eq!(tv.asked.last().map(String::as_str), Some("POST /stop"));

        let mut n = 0;
        let mut last = 0;
        for (name, ts) in &tv.fetched {
            assert_eq!(*name, format!("{}.ts", n / 25));
            // (What's in it first, so playing can begin with any of them.)
            let of = |p: &[u8]| u16::from_be_bytes([p[1] & 0x1f, p[2]]);
            assert_eq!((of(ts), of(&ts[188..])), (0, 0x1000), "{name}");
            let pictures = carried(ts, 0x100);
            assert_eq!(pictures.len(), 25);
            assert!(pictures[0].1.windows(5).any(|w| w == [0, 0, 0, 1, 0x67]) && pictures[0].1.windows(5).any(|w| w == [0, 0, 0, 1, 0x68]));
            for (at, picture) in pictures {
                assert!(picture.starts_with(&[0, 0, 0, 1, 9]) && picture.windows(12).any(|w| w.starts_with(format!("picture {n} ").as_bytes())), "{n}");
                assert!(at > last && at.abs_diff(TICKS + n * TICKS / 25) < 10, "{n}: {at}");
                (last, n) = (at, n + 1);
            }
        }
    }

    /// The list: six of the seconds there are, those before them gone
    /// from it, and the older ones no longer kept.
    #[test]
    fn the_list_moves_on() {
        let mut listed = Listed::default();
        for _ in 0..20 {
            listed.add(1.0, vec![0]);
        }
        let text = listed.text();
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:14\n") && text.contains("\n14.ts\n") && text.ends_with("\n19.ts\n") && !text.contains("\n13.ts\n"), "{text}");
        assert_eq!((listed.segments.len(), listed.segments[0].number), (KEPT, 10));
    }

    /// Sound beside the pictures, without a hole in it where none was
    /// captured.
    #[test]
    fn its_sound() {
        let (tv, at, credentials) = fake::paired("1234");
        let live = Live::begin(at, &credentials, &options(true)).unwrap();
        if let Some(why) = live.silent() {
            assert_eq!(live.sounds(), None);
            return eprintln!("{why}");
        }
        assert_eq!(live.sounds(), Some(RATE));
        shown(&live, 3, true);
        // (Three more seconds in which the computer plays nothing.)
        let start = live.making.lock().unwrap().start.unwrap();
        for n in 76..=150 {
            live.show(&picture(n, n % 25 == 0), n % 25 == 0, (1280, 720), start + Duration::from_millis(u64::from(n) * 40)).unwrap();
        }
        wait_for(&tv, |tv| tv.fetched.len() >= 6);
        drop(live);
        let tv = tv.lock().unwrap();
        let mut next = None;
        for (_, ts) in &tv.fetched {
            for (at, mut frames) in carried(ts, 0x101) {
                assert_eq!(at, next.unwrap_or(at), "a hole");
                let mut heard = at;
                while !frames.is_empty() {
                    assert_eq!((frames[0], frames[1]), (0xff, 0xf1));
                    let long = usize::from(frames[3] & 3) << 11 | usize::from(frames[4]) << 3 | usize::from(frames[5]) >> 5;
                    frames.drain(..long);
                    heard += FRAME;
                }
                next = Some(heard);
            }
        }
        // (To the last cut, but for what may still have been on its way.)
        let behind = (TICKS + 6 * TICKS).saturating_sub(next.expect("sound"));
        assert!(behind < TICKS / 2, "{behind}");
    }

    #[test]
    fn as_loud_as_the_computer() {
        let samples = [1000, -20_000, i16::MAX, i16::MIN];
        assert_eq!(as_loud(&samples, 1.0), samples);
        assert_eq!(as_loud(&samples, 0.0), [0; 4]);
        let half = as_loud(&samples, 0.5);
        assert!(half[0] > 0 && half[0] < 500 && half[1] < 0 && half[1] > -10_000, "{half:?}");
    }

    /// Pictures and sound that come with a stamp from before the last
    /// one's: a stream never goes back.
    #[test]
    fn never_back_in_time() {
        let mut making = Making { out: ts::Stream::new(true), start: None, from: 0, last: 0, sets: Default::default(), voice: None };
        let start = Instant::now();
        for (n, ms) in [100, 140, 140, 120, 180].into_iter().enumerate() {
            making.picture(&picture(n as u32, n == 0), start + Duration::from_millis(ms)).unwrap();
        }
        let at: Vec<u64> = carried(&making.out.take(), 0x100).into_iter().map(|(at, _)| at - TICKS).collect();
        assert_eq!(at, [0, 3600, 3601, 3602, 7200]);

        let Ok(encoder) = Aac::new(RATE, 2, aac::SOUND_BITRATE) else { return eprintln!("no libfdk-aac here") };
        let mut voice = Voice { encoder, next: None, rest: Vec::new() };
        let mut out = ts::Stream::new(true);
        voice.put(&[500; 48_000 * 2], 0, &mut out).unwrap();
        // (Half of this second has been heard.)
        voice.put(&[500; 48_000 * 2], TICKS / 2, &mut out).unwrap();
        assert!(voice.reaches().abs_diff(TICKS * 3 / 2) < 10, "{}", voice.reaches());
        // (And none for a second after it.)
        voice.put(&[500; 4_800 * 2], TICKS * 5 / 2, &mut out).unwrap();
        assert!(voice.reaches().abs_diff(TICKS * 26 / 10) < 10, "{}", voice.reaches());
    }

    /// Someone there closes it: the sender hears of it by the list no
    /// longer being asked for.
    #[test]
    fn closed_at_the_receiver() {
        let (tv, at, credentials) = fake::paired("1234");
        tv.lock().unwrap().leaves = Some(Duration::from_millis(300));
        let (said, heard) = std::sync::mpsc::channel();
        let ended: Option<Arc<dyn Fn() + Send + Sync>> = Some(Arc::new(move || said.send(()).unwrap_or_default()));
        let live = Live::begin_with(at, &credentials, &Options { ended, ..options(false) }, Duration::from_millis(500)).unwrap();
        shown(&live, 4, false);
        heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(live.ended().as_deref(), Some("it was stopped at the receiver"));
        assert!(live.show(&picture(0, true), true, (1280, 720), Instant::now()).is_err());
    }
}
