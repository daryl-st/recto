//! The voice of the desktop: speech-dispatcher, which most Linux desktops have
//! for their screen reader. It is spoken to over a socket on this computer,
//! and says when it is done. Recto brings no voice of its own.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(4);

pub enum Say {
    /// Says this, in place of anything before it.
    Text(u64, String),
    Hush,
    /// How many times as fast as usual.
    Speed(f32),
    /// From 0 to 1, for what is said from now on.
    Volume(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    Ready,
    Done(u64),
    Failed(u64),
    /// Nothing can speak: there is no service, or it has no voice.
    NoService,
    NoVoice,
}

enum In {
    Say(Say),
    /// Every line of an answer, less its number.
    Reply(u16, Vec<String>),
    Event(u16, String),
    /// Recto is done with it, or the service went away.
    Gone(bool),
}

/// Starts a voice for a language, such as "en". It ends when the sender is
/// dropped.
pub fn start(language: String, speed: f32) -> (Sender<Say>, async_channel::Receiver<Heard>) {
    let (say, wishes) = channel();
    let (news, heard) = async_channel::unbounded();
    let work = move || {
        if let Err(trouble) = speak(&language, speed, wishes, &news) {
            _ = news.send_blocking(trouble);
        }
    };
    std::thread::Builder::new().name("voice".into()).spawn(work).expect("cannot start a thread");
    (say, heard)
}

fn connect() -> Option<UnixStream> {
    let named = std::env::var("SPEECHD_ADDRESS").ok().and_then(|address| address.strip_prefix("unix_socket:").map(PathBuf::from));
    let path = named.or_else(|| Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("speech-dispatcher/speechd.sock")))?;
    if let Ok(stream) = UnixStream::connect(&path) {
        return Some(stream);
    }
    // Where the desktop does not start it by itself.
    _ = std::process::Command::new("speech-dispatcher").arg("--spawn").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().ok()?;
    (0..20).find_map(|_| {
        std::thread::sleep(Duration::from_millis(100));
        UnixStream::connect(&path).ok()
    })
}

/// How the service counts speed: from -100 to 100, where 0 is as usual. Set so
/// that espeak, which most have, is as many times faster as asked for.
fn rate(speed: f32) -> i32 {
    let rate = if speed >= 1.0 { (speed - 1.0) * 64.0 } else { (speed - 1.0) * 184.0 };
    rate.round().clamp(-100.0, 100.0) as i32
}

struct Line {
    stream: UnixStream,
    inbox: Receiver<In>,
    /// What came in while an answer was waited for.
    later: VecDeque<In>,
}

impl Line {
    fn next(&mut self) -> In {
        self.later.pop_front().or_else(|| self.inbox.recv().ok()).unwrap_or(In::Gone(true))
    }

    fn answer(&mut self) -> Result<(u16, Vec<String>), Heard> {
        loop {
            match self.inbox.recv_timeout(PATIENCE) {
                Ok(In::Reply(code, lines)) => return Ok((code, lines)),
                Ok(In::Gone(false)) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Err(Heard::NoService),
                Ok(other) => self.later.push_back(other),
            }
        }
    }

    fn ask(&mut self, command: &str) -> Result<(u16, Vec<String>), Heard> {
        self.stream.write_all(format!("{command}\r\n").as_bytes()).map_err(|_| Heard::NoService)?;
        self.answer()
    }
}

/// Reads what the service says, and sorts answers from news.
fn listen(stream: UnixStream, inbox: &Sender<In>) {
    let mut lines = Vec::new();
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        let line = line.trim_end();
        let (Some(code), Some(text)) = (line.get(..3).and_then(|code| code.parse().ok()), line.get(4..)) else { continue };
        lines.push(text.to_owned());
        if line.as_bytes()[3] == b'-' {
            continue;
        }
        let lines = std::mem::take(&mut lines);
        // News are numbered from 700, and begin with the message they are about.
        let sent = if code >= 700 { In::Event(code, lines[0].clone()) } else { In::Reply(code, lines) };
        if inbox.send(sent).is_err() {
            return;
        }
    }
    _ = inbox.send(In::Gone(false));
}

fn speak(language: &str, speed: f32, wishes: Receiver<Say>, news: &async_channel::Sender<Heard>) -> Result<(), Heard> {
    let stream = connect().ok_or(Heard::NoService)?;
    let (sender, inbox) = channel();
    let (from, said) = (stream.try_clone().map_err(|_| Heard::NoService)?, sender.clone());
    std::thread::spawn(move || listen(from, &said));
    std::thread::spawn(move || {
        while let Ok(wish) = wishes.recv() {
            if sender.send(In::Say(wish)).is_err() {
                return;
            }
        }
        _ = sender.send(In::Gone(true));
    });
    let mut line = Line { stream, inbox, later: VecDeque::new() };
    line.ask("SET self CLIENT_NAME recto:recto:reading")?;
    // It comes with a voice that only says that there is none.
    let is_real = |voice: &String| !voice.starts_with("dummy\t") && voice.contains('\t');
    if !line.ask("LIST SYNTHESIS_VOICES")?.1.iter().any(is_real) {
        _ = line.stream.write_all(b"QUIT\r\n");
        return Err(Heard::NoVoice);
    }
    let two = language.get(..2).filter(|two| two.bytes().all(|byte| byte.is_ascii_alphabetic()));
    if let Some(two) = two {
        line.ask(&format!("SET self LANGUAGE {}", two.to_lowercase()))?;
    }
    line.ask("SET self NOTIFICATION ALL ON")?;
    line.ask("SET self PRIORITY MESSAGE")?;
    line.ask(&format!("SET self RATE {}", rate(speed)))?;
    _ = news.send_blocking(Heard::Ready);

    // What is being said, as Recto counts and as the service does.
    let mut now: Option<(u64, String)> = None;
    loop {
        match line.next() {
            In::Say(Say::Text(number, text)) => {
                if now.take().is_some() {
                    line.ask("CANCEL self")?;
                }
                line.ask("SPEAK")?;
                // A line with only a point would end the message.
                let text = text.replace(['\r', '\n'], " ");
                let dot = if text.starts_with('.') { "." } else { "" };
                let (code, lines) = line.ask(&format!("{dot}{text}\r\n."))?;
                match lines.first().filter(|_| (200..300).contains(&code)) {
                    Some(id) => now = Some((number, id.clone())),
                    None => _ = news.send_blocking(Heard::Failed(number)),
                }
            }
            In::Say(Say::Hush) => {
                if now.take().is_some() {
                    line.ask("CANCEL self")?;
                }
            }
            In::Say(Say::Speed(speed)) => _ = line.ask(&format!("SET self RATE {}", rate(speed)))?,
            In::Say(Say::Volume(volume)) => _ = line.ask(&format!("SET self VOLUME {}", (volume.clamp(0.0, 1.0) * 200.0 - 100.0).round()))?,
            // 702 is the end, and 703 that something else made it stop.
            In::Event(702 | 703, id) if now.as_ref().is_some_and(|now| now.1 == id) => {
                if let Some((number, _)) = now.take() {
                    _ = news.send_blocking(Heard::Done(number));
                }
            }
            In::Event(..) | In::Reply(..) => {}
            In::Gone(true) => {
                _ = line.stream.write_all(b"CANCEL self\r\nQUIT\r\n");
                return Ok(());
            }
            In::Gone(false) => return Err(Heard::NoService),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// Answers as the service does, and is done with a sentence at once.
    fn stand_in(listener: &UnixListener, voices: &str) -> Vec<String> {
        let (mut stream, _) = listener.accept().unwrap();
        let mut heard = Vec::new();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let mut count = 40;
        while let Some(Ok(line)) = lines.next() {
            let answer = match line.as_str() {
                "LIST SYNTHESIS_VOICES" => format!("{voices}249 OK VOICE LIST SENT\r\n"),
                "SPEAK" => {
                    stream.write_all(b"230 OK RECEIVING DATA\r\n").unwrap();
                    let text: Vec<String> = lines.by_ref().map_while(Result::ok).take_while(|line| line != ".").collect();
                    heard.push(text.join("|"));
                    count += 1;
                    format!("225-{count}\r\n225 OK MESSAGE QUEUED\r\n701-{count}\r\n701-7\r\n701 BEGIN\r\n702-{count}\r\n702-7\r\n702 END\r\n")
                }
                "QUIT" => break,
                _ => {
                    heard.push(line);
                    "200 OK\r\n".into()
                }
            };
            stream.write_all(answer.as_bytes()).unwrap();
        }
        heard
    }

    #[test]
    fn speaks_and_says_when_it_is_done_or_cannot() {
        let folder = std::env::temp_dir().join(format!("recto-voice-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sock");
        let listener = UnixListener::bind(&path).unwrap();
        // SAFETY: no other test reads or changes the environment.
        unsafe { std::env::set_var("SPEECHD_ADDRESS", format!("unix_socket:{}", path.display())) };
        let service = std::thread::spawn(move || {
            let first = stand_in(&listener, "249-dummy\ten\tnone\r\n");
            (first, stand_in(&listener, "249-Alan\ten\tnone\r\n"))
        });
        let (_say, heard) = start("en".into(), 1.0);
        assert_eq!(heard.recv_blocking(), Ok(Heard::NoVoice));

        let (say, heard) = start("en-GB".into(), 2.0);
        assert_eq!(heard.recv_blocking(), Ok(Heard::Ready));
        say.send(Say::Text(1, "Once upon\na time.".into())).unwrap();
        assert_eq!(heard.recv_blocking(), Ok(Heard::Done(1)));
        say.send(Say::Volume(0.5)).unwrap();
        say.send(Say::Text(2, ".5 of it.".into())).unwrap();
        assert_eq!(heard.recv_blocking(), Ok(Heard::Done(2)));
        drop(say);
        let (_, all) = service.join().unwrap();
        for expected in ["SET self LANGUAGE en", "SET self RATE 64", "Once upon a time.", "SET self VOLUME 0", "..5 of it."] {
            assert!(all.iter().any(|line| line == expected), "{expected} in {all:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn speed_is_counted_as_the_service_does() {
        assert_eq!([0.8, 1.0, 1.4, 2.0].map(rate), [-37, 0, 26, 64]);
    }
}
