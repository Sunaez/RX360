//! Xbox 360 games, played with the emulator Xenia Canary.
pub mod config;
pub mod gpd;
pub mod library;
pub mod menu;
pub mod names;
pub mod pages;
pub mod profile;
pub mod signin;
pub mod title;
pub mod wiki;
pub mod work;
pub mod xenia;

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        path::PathBuf,
        sync::{Arc, Mutex},
    };

    /// An empty folder for one test.
    pub(crate) fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx360-xbox-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A pretend website: its address, and what it was asked for. An answer that starts with
    /// `http` leads on to that address.
    pub(crate) fn server(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![]));
        let seen = log.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let mut line = String::new();
                if r.read_line(&mut line).is_err() {
                    continue;
                }
                let mut h = String::new();
                while r.read_line(&mut h).is_ok_and(|n| n > 2) {
                    h.clear();
                }
                let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                let body = answer(&path);
                seen.lock().unwrap().push(path);
                let mut c = r.into_inner();
                let _ = match body {
                    Some(b) if b.starts_with(b"http") => write!(c, "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", String::from_utf8_lossy(&b)),
                    Some(b) => write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).and_then(|()| c.write_all(&b)),
                    None => write!(c, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        (base, log)
    }
}
