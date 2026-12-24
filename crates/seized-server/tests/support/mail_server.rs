//! Also used by the tests of the production client in `seized-schematic`.

/// A mail server for one conversation, without encryption, that refuses recipients when asked
/// to: its port, and what it was told.
pub fn mail_server(refuse: bool) -> (u16, std::thread::JoinHandle<String>) {
    use std::io::{BufRead as _, BufReader, Write as _};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let talk = std::thread::spawn(move || {
        let (stream, _) = l.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        let mut told = String::new();
        let mut in_data = false;
        out.write_all(b"220 test\r\n").unwrap();
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            told.push_str(&line);
            told.push('\n');
            let answer = match line.get(..4).unwrap_or("") {
                _ if in_data && line == "." => {
                    in_data = false;
                    "250 taken"
                }
                _ if in_data => continue,
                "RCPT" if refuse => "550 nobody here",
                "DATA" => {
                    in_data = true;
                    "354 go on"
                }
                "QUIT" => break,
                _ => "250 fine",
            };
            if out.write_all(format!("{answer}\r\n").as_bytes()).is_err() {
                break;
            }
        }
        told
    });
    (port, talk)
}
