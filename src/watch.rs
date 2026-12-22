//! watch files for changes, abstracting over platform-specific kernel APIs

#[cfg(any(target_os = "macos", target_os = "freebsd"))]
mod imp {
    use std::fs::File;
    use std::os::unix::io::AsRawFd;
    use std::ptr;

    pub const EVFILT_VNODE: i16 = -4;
    pub const EV_ADD: u16 = 0x1;
    pub const EV_ENABLE: u16 = 0x4;
    pub const EV_CLEAR: u16 = 0x20;

    pub const NOTE_DELETE: u32 = 0x0000_0001;
    pub const NOTE_WRITE: u32 = 0x0000_0002;
    pub const NOTE_RENAME: u32 = 0x0000_0020;

    /// a file nothing has happened to for so long is complete
    const SETTLED: Timespec = Timespec { tv_sec: 0, v_nsec: 20_000_000 };

    #[derive(Debug)]
    #[repr(C)]
    pub struct Timespec {
        tv_sec: isize,
        v_nsec: usize,
    }

    #[derive(Debug, Clone, Default)]
    #[repr(C)]
    pub struct Kevent {
        pub ident: u64,
        pub filter: i16,
        pub flags: u16,
        pub fflags: u32,
        pub data: i64,
        pub udata: u64,
    }

    impl Kevent {
        /// constructor for an event filter, which filters for write events on vnodes
        #[must_use]
        pub const fn wait_for_write_on(fd: i32) -> Self {
            #[allow(clippy::cast_sign_loss)]
            Self {
                ident: fd as u64,
                filter: EVFILT_VNODE,
                flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                // some editors do not write to a file directly,
                // but create a new file and rename that to the
                // old file, which then results in a DELETE on
                // that, or rename the old one and write a new one
                fflags: NOTE_DELETE | NOTE_WRITE | NOTE_RENAME,
                data: 0,
                udata: 0,
            }
        }
    }

    /// encapsulates a kernel queue file descriptor.
    #[derive(Debug, Clone)]
    pub struct Kqueue {
        fd: i32,
    }

    impl Kqueue {
        #[must_use]
        pub fn create() -> Self {
            let queue_fd = unsafe { kqueue() };
            assert!(queue_fd >= 0, "{}", std::io::Error::last_os_error());
            Self { fd: queue_fd }
        }

        /// waits until one of the files is written; the first must be there,
        /// the others may be missing
        pub fn wait_for_write_on_files(&self, names: &[String]) -> std::io::Result<()> {
            let mut files = Vec::new();
            for (i, name) in names.iter().enumerate() {
                match File::open(name) {
                    Ok(f) => files.push(f),
                    Err(e) if i == 0 => return Err(e),
                    Err(_) => {}
                }
            }
            // (closing a file ends the wait for it)
            let changes: Vec<Kevent> = files.iter().map(|f| Kevent::wait_for_write_on(f.as_raw_fd())).collect();
            let mut event = [Kevent::default()];
            let n = i32::try_from(changes.len()).expect("a few files");
            let res = unsafe { kevent(self.fd, changes.as_ptr(), n, event.as_mut_ptr(), 1, ptr::null()) };
            assert!(res >= 0, "{}", std::io::Error::last_os_error());
            // a file is emptied before it is written, or not there yet
            while unsafe { kevent(self.fd, ptr::null(), 0, event.as_mut_ptr(), 1, &SETTLED) } > 0 {}
            for _ in 0..100 {
                if std::path::Path::new(&names[0]).exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(())
        }
    }

    #[link(name = "c")]
    extern "C" {
        pub fn kqueue() -> i32;
        pub fn kevent(
            kq: i32,
            changelist: *const Kevent,
            nchanges: i32,
            eventlist: *mut Kevent,
            nevents: i32,
            timeout: *const Timespec,
        ) -> i32;
    }

    #[cfg(test)]
    mod tests {
        use super::{Kevent, Kqueue};

        #[test]
        fn kevent_construction() {
            let kevent = Kevent::wait_for_write_on(0);
            assert!(kevent.ident == 0);
        }

        #[test]
        fn kqueue_construction() {
            let kqueue = Kqueue::create();
            assert!(kqueue.fd >= 0);
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::ffi::CString;

    // inotify event masks
    const IN_CLOSE_WRITE: u32 = 0x0000_0008;
    const IN_DELETE_SELF: u32 = 0x0000_0400;
    const IN_MOVE_SELF: u32 = 0x0000_0800;

    const POLLIN: i16 = 1;
    /// a replaced file nobody has written to for so long is complete
    const SETTLED: i32 = 50;

    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }

    extern "C" {
        fn inotify_init() -> i32;
        fn inotify_add_watch(fd: i32, pathname: *const core::ffi::c_char, mask: u32) -> i32;
        fn inotify_rm_watch(fd: i32, wd: i32) -> i32;
        fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
        fn poll(fds: *mut PollFd, n: core::ffi::c_ulong, timeout: i32) -> i32;
    }

    pub struct Kqueue {
        fd: i32,
    }

    impl Kqueue {
        #[must_use]
        pub fn create() -> Self {
            let fd = unsafe { inotify_init() };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            Self { fd }
        }

        /// waits until one of the files is written; the first is waited for
        /// if it is missing, the others are left out then
        pub fn wait_for_write_on_files(&self, names: &[String]) -> std::io::Result<()> {
            let paths = names.iter().map(|n| CString::new(n.as_str())).collect::<Result<Vec<_>, _>>()?;
            // a file was replaced: its new self may be complete already
            // (renamed into place), or its writer is still at it
            let mut replaced = false;
            loop {
                let mut watches = Vec::new();
                for (i, path) in paths.iter().enumerate() {
                    // Add (or re-add after a replacement) a watch on the
                    // current inode.
                    loop {
                        let wd = unsafe { inotify_add_watch(self.fd, path.as_ptr(), IN_CLOSE_WRITE | IN_DELETE_SELF | IN_MOVE_SELF) };
                        if wd >= 0 {
                            watches.push(wd);
                        } else if i == 0 {
                            // File doesn't exist yet (editor is mid-rename); retry shortly.
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        break;
                    }
                }
                let seen = self.events(if replaced { SETTLED } else { -1 })?;
                let written = seen.map_or(true, |mask| mask & IN_CLOSE_WRITE != 0);
                let gone = seen.is_some_and(|mask| mask & (IN_DELETE_SELF | IN_MOVE_SELF) != 0);
                replaced |= gone;
                // (what else comes is about watches removed before, so
                // they are removed only when there is a reason)
                if written || gone {
                    for wd in watches {
                        unsafe { inotify_rm_watch(self.fd, wd) };
                    }
                }
                if written {
                    return Ok(());
                }
            }
        }

        /// what happened, all in one mask; None: nothing for so many
        /// milliseconds (-1: waits for ever)
        fn events(&self, timeout: i32) -> std::io::Result<Option<u32>> {
            let mut p = PollFd { fd: self.fd, events: POLLIN, revents: 0 };
            if unsafe { poll(&mut p, 1, timeout) } == 0 {
                return Ok(None);
            }
            let mut buf = [0u8; 4096];
            let n = unsafe { read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            let n = usize::try_from(n).map_err(|_| std::io::Error::last_os_error())?;
            // inotify_event layout: wd(i32) mask(u32) cookie(u32) len(u32) name[len]
            let word = |at: usize| u32::from_ne_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
            let (mut mask, mut at) = (0, 0);
            while at + 16 <= n {
                mask |= word(at + 4);
                at += 16 + word(at + 12) as usize;
            }
            Ok(Some(mask))
        }
    }

    impl Drop for Kqueue {
        fn drop(&mut self) {
            unsafe { close(self.fd) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::Kqueue;

        #[test]
        fn kqueue_construction() {
            let kqueue = Kqueue::create();
            assert!(kqueue.fd >= 0);
        }
    }
}

pub use imp::Kqueue;

#[cfg(test)]
mod tests {
    use super::Kqueue;
    use std::fs;
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;

    /// every way to save either file ends the wait, and nothing else does
    #[test]
    fn a_write_to_any_file_is_seen() {
        let dir = std::env::temp_dir().join(format!("mato-watch-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| dir.join(n).display().to_string();
        for f in ["a.md", "b.bib", "c"] {
            fs::write(at(f), "1").unwrap();
        }
        let names = vec![at("a.md"), at("b.bib"), at("missing.bib")];
        let (tx, rx) = channel();
        let watcher = std::thread::spawn(move || {
            let k = Kqueue::create();
            for _ in 0..5 {
                k.wait_for_write_on_files(&names).unwrap();
                tx.send(()).unwrap();
            }
        });
        let quiet = || assert_eq!(rx.recv_timeout(Duration::from_millis(200)), Err(RecvTimeoutError::Timeout));
        let saves: [(&str, &dyn Fn()); 5] = [
            ("the text", &|| fs::write(at("a.md"), "2").unwrap()),
            ("the sources", &|| fs::write(at("b.bib"), "2").unwrap()),
            ("another file put in its place", &|| {
                fs::write(at("new"), "3").unwrap();
                fs::rename(at("new"), at("b.bib")).unwrap();
            }),
            ("moved away and written anew", &|| {
                fs::rename(at("a.md"), at("a.md~")).unwrap();
                fs::write(at("a.md"), "3").unwrap();
            }),
            ("the sources again", &|| fs::write(at("b.bib"), "4").unwrap()),
        ];
        for (what, save) in saves {
            quiet();
            fs::write(at("c"), "2").unwrap();
            quiet();
            save();
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(()), "{what}");
        }
        watcher.join().unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }
}
