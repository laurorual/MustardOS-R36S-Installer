// SPDX-License-Identifier: GPL-2.0-or-later
//! The log of the last operations: one small text file, the newest at the end,
//! written line by line, so that a crash leaves what came before it. People
//! post it in public: no folder of theirs goes in, and the caller gives no
//! volume names or serial numbers.
use crate::error::{Code, Result};
use crate::image::Stage;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Android adds ".txt" to anything else; it also opens everywhere.
pub const NAME: &str = "MustardOS-R36S-Installer-log.txt";
/// The first line of each operation, after the time; the version follows.
pub const START: &str = "MustardOS R36S Installer v";
/// Operations in the file, the new one included: an error and the attempts
/// around it, and still short enough to read.
const KEEP: usize = 5;
/// A long stage tells how far it is this often.
const EVERY: Duration = Duration::from_secs(30);

struct Running {
    stage: Stage,
    from: u64,
    done: u64,
    total: u64,
    since: Instant,
    told: Instant,
}

pub struct Log {
    /// None when no file could be made: the operation goes on without it.
    out: Option<File>,
    /// Minutes from UTC to the user's clock.
    zone: i32,
    hide: Vec<(String, String)>,
    now: Option<Running>,
    last: Option<Stage>,
}

fn mb(bytes: u64) -> u64 {
    bytes / 1_000_000
}

/// "2026-12-27 02:10:11" for seconds since 1970 (days to a date: Howard
/// Hinnant's civil_from_days).
fn clock(seconds: i64) -> String {
    let (days, s) = (seconds.div_euclid(86400) + 719_468, seconds.rem_euclid(86400));
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let m = (5 * day + 2) / 153;
    let (d, month) = (day - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// What never goes in the file: the home folder and the user's name in paths.
pub fn personal(home: &str) -> Vec<(String, String)> {
    let home = home.trim_end_matches(['/', '\\']);
    let mut hide = vec![(home.to_string(), "~".to_string())];
    if let Some(user) = home.rsplit(['/', '\\']).next() {
        hide.extend(['/', '\\'].map(|s| (format!("{s}{user}{s}"), format!("{s}...{s}"))));
    }
    hide.retain(|(from, _)| from.len() > 2);
    hide
}

/// What stays of the file when another operation starts.
fn older(text: &str) -> String {
    let mut at = 0;
    let mut starts = Vec::new();
    for line in text.split_inclusive('\n') {
        // "2026-12-27 02:10:11  " comes first
        if line.get(21..).is_some_and(|l| l.starts_with(START)) {
            starts.push(at);
        }
        at += line.len();
    }
    match starts.get((starts.len() + 1).saturating_sub(KEEP)) {
        Some(&from) => format!("{}\n\n", text[from..].trim_end()),
        None => String::new(),
    }
}

/// Leaves only the last operations in the file, ready for the next one.
fn trim(mut file: File) -> std::io::Result<File> {
    let mut old = Vec::new();
    // one that can't be read starts again
    let _ = file.read_to_end(&mut old);
    let old = older(&String::from_utf8_lossy(&old));
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(old.as_bytes())?;
    Ok(file)
}

impl Log {
    /// `out`: the file with the operations before this one, open to read and
    /// write.
    pub fn new(out: Option<File>, zone: i32, hide: Vec<(String, String)>) -> Log {
        Log { out: out.and_then(|f| trim(f).ok()), zone, hide, now: None, last: None }
    }

    /// Writes `to` wherever a line has `from`.
    pub fn hide(&mut self, from: String, to: String) {
        if !from.is_empty() {
            self.hide.insert(0, (from, to));
        }
    }

    pub fn line(&mut self, text: &str) {
        let Some(out) = &mut self.out else { return };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let text = self.hide.iter().fold(text.to_string(), |t, (from, to)| t.replace(from, to));
        let _ = out.write_all(format!("{}  {}\n", clock(now + i64::from(self.zone) * 60), text.replace('\n', " ")).as_bytes());
    }

    pub fn progress(&mut self, stage: Stage, done: u64, total: u64) {
        if self.now.as_ref().is_none_or(|r| r.stage != stage) {
            // the last call of a stage may come twice
            if self.now.is_none() && self.last == Some(stage) && done >= total {
                return;
            }
            let resumed = if stage == Stage::Download && mb(done) > 0 && done < total { format!(", from {} MB on", mb(done)) } else { String::new() };
            self.line(&format!("{stage:?}: {} MB{resumed}", mb(total)));
            let t = Instant::now();
            self.now = Some(Running { stage, from: done, done, total, since: t, told: t });
        }
        let Some(r) = &mut self.now else { return };
        (r.done, r.total) = (done, total);
        if done >= total {
            let s = r.since.elapsed().as_secs_f64();
            let speed = if s >= 1.0 { format!(", {:.1} MB/s", (done - r.from) as f64 / 1e6 / s) } else { String::new() };
            (self.now, self.last) = (None, Some(stage));
            self.line(&format!("{stage:?}: finished in {s:.0} s{speed}"));
        } else if r.told.elapsed() >= EVERY {
            r.told = Instant::now();
            self.line(&format!("{stage:?}: {} of {} MB", mb(done), mb(total)));
        }
    }

    pub fn end(&mut self, result: &Result<()>) {
        let at = self.now.take().map_or(String::new(), |r| format!(" in {:?} at {} of {} MB", r.stage, mb(r.done), mb(r.total)));
        match result {
            Ok(()) => self.line("Finished: OK"),
            Err(e) if e.code == Code::Cancelled => self.line(&format!("Stopped by the user{at}")),
            Err(e) => self.line(&format!("FAILED{at}: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    fn written(zone: i32, hide: Vec<(String, String)>, f: impl FnOnce(&mut Log)) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        f(&mut Log::new(Some(File::create(&path).unwrap()), zone, hide));
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn dates() {
        assert_eq!(clock(0), "1970-01-01 00:00:00");
        assert_eq!(clock(951_782_399), "2000-02-28 23:59:59");
        assert_eq!(clock(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(clock(1_798_347_205), "2026-12-27 04:53:25");
        assert_eq!(clock(1_798_761_599), "2026-12-31 23:59:59");
        assert_eq!(clock(-1), "1969-12-31 23:59:59");
    }

    #[test]
    fn stages_and_the_end() {
        let t = written(-180, vec![], |l| {
            for done in [100, 200, 400, 400] {
                l.progress(Stage::Download, done * 1_000_000, 400_000_000);
            }
            l.progress(Stage::Write, 0, 2_000_000_000);
            l.progress(Stage::Write, 900_000_000, 2_000_000_000);
            l.end(&Err(Error::new(Code::CardIo, "no answer\nfrom the reader")));
        });
        let lines: Vec<_> = t.lines().map(|l| &l[21..]).collect();
        assert_eq!(lines, ["Download: 400 MB, from 100 MB on", "Download: finished in 0 s", "Write: 2000 MB",
            "FAILED in Write at 900 of 2000 MB: CardIo: no answer from the reader"]);
    }

    #[test]
    fn a_stage_again_is_told_again() {
        let t = written(0, vec![], |l| {
            for done in [0, 5, 5, 0, 5] {
                l.progress(Stage::Check, done * 1_000_000, 5_000_000);
            }
            l.end(&Ok(()));
        });
        assert_eq!(t.matches("Check: 5 MB").count(), 2, "{t}");
        assert!(t.ends_with("Finished: OK\n"));
    }

    #[test]
    fn nothing_personal() {
        for (home, text, want) in [
            ("/home/ana", "/home/ana/Downloads/x: gone", "~/Downloads/x: gone"),
            ("/home/ana", "/run/media/ana/USB/x", "/run/media/.../USB/x"),
            ("C:\\Users\\Ana", "C:\\Users\\Ana\\Downloads\\x", "~\\Downloads\\x"),
            ("C:\\Users\\Ana", "D:\\Ana\\x banana", "D:\\...\\x banana"),
            ("/", "/dev/sdb", "/dev/sdb"),
            ("", "a", "a"),
        ] {
            assert_eq!(written(0, personal(home), |l| l.line(text))[21..].trim_end(), want);
        }
        let t = written(0, personal("/home/ana"), |l| {
            l.hide("/home/ana/My things/x.img.xz".into(), "x.img.xz".into());
            l.line("/home/ana/My things/x.img.xz: gone");
        });
        assert_eq!(&t[21..], "x.img.xz: gone\n");
    }

    #[test]
    fn the_last_five_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        let run = |n: usize| {
            let f = File::options().read(true).write(true).create(true).truncate(false).open(&path).unwrap();
            let mut l = Log::new(Some(f), 0, vec![]);
            l.line(&format!("{START}0.1.{n}, Linux"));
            l.line(&format!("Operation: {n}"));
            if n != 6 {
                l.end(&Ok(())); // 6 was killed
            }
        };
        let kept = || -> Vec<String> {
            let t = std::fs::read_to_string(&path).unwrap();
            assert!(!t.starts_with('\n') && !t.contains("\n\n\n"), "{t}");
            t.split("\n\n").map(|o| {
                assert!(o[21..].starts_with(START), "{t}");
                o.lines().nth(1).unwrap()[21..].trim_start_matches("Operation: ").to_string()
            }).collect()
        };
        run(1);
        assert_eq!(kept(), ["1"]);
        (2..=5).for_each(run);
        assert_eq!(kept(), ["1", "2", "3", "4", "5"]);
        (6..=8).for_each(run);
        assert_eq!(kept(), ["4", "5", "6", "7", "8"]);
        // something else in its place
        std::fs::write(&path, b"\xff\xfe not a log \xc3\n").unwrap();
        run(9);
        assert_eq!(kept(), ["9"]);
    }

    #[test]
    fn no_file_no_harm() {
        let mut l = Log::new(None, 0, vec![]);
        l.progress(Stage::Write, 0, 10);
        l.end(&Ok(()));
    }
}
