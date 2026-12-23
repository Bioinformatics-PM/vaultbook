//! `vaultbook-devserver <vault> [port] [data folder]`: the reader in a browser, with a vault as its
//! built-in book. Development only.

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::Arc,
    thread,
    time::Instant,
};

use anyhow::{Context, Result};
use vaultbook_core::{library::Library, source::Files};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let vault = PathBuf::from(args.first().context("usage: vaultbook-devserver <vault> [port] [data folder]")?);
    let port = args.get(1).map_or("4180", String::as_str);
    let data = args.get(2).map_or_else(|| format!("{ROOT}/target/devserver").into(), PathBuf::from);

    let start = Instant::now();
    let library = Arc::new(Library::open(data, move || {
        let mut files = Files::from_dir(&vault)?;
        if files.config.is_none() {
            files.config = Some(fs::read_to_string(format!("{ROOT}/books/bioinformatics.toml"))?);
        }
        Ok(files)
    })?);
    println!("library ready in {:?}", start.elapsed());

    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).with_context(|| format!("cannot use port {port}"))?;
    println!("http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let (stream, library) = (stream?, library.clone());
        thread::spawn(move || {
            // A browser that closes a connection early is not a problem.
            if let Err(error) = answer(&library, stream) {
                eprintln!("{error:#}");
            }
        });
    }
    Ok(())
}

/// Answers one request, then closes the connection.
fn answer(library: &Library, stream: TcpStream) -> Result<()> {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        // Browsers open connections ahead of time and may never use them.
        return Ok(());
    }
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or_default().to_owned();
    let path = words.next().unwrap_or("/").split('?').next().unwrap_or("/").to_owned();
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse()?;
        }
    }
    let (status, mime, body) = if method == "POST" {
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        match serde_json::from_slice(&body).context("bad request").and_then(|request| library.call(request)) {
            Ok(value) => ("200 OK", "application/json", value.to_string().into_bytes()),
            Err(error) => ("400 Bad Request", "text/plain; charset=utf-8", format!("{error:#}").into_bytes()),
        }
    } else {
        file(&path)
    };
    let mut stream = &stream;
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(())
}

/// A file of the interface.
fn file(path: &str) -> (&'static str, &'static str, Vec<u8>) {
    let path = if path == "/" { "/index.html" } else { path };
    let bytes = if path.contains("..") { None } else { fs::read(format!("{ROOT}/ui{path}")).ok() };
    let Some(bytes) = bytes else {
        return ("404 Not Found", "text/plain", b"not found".to_vec());
    };
    let mime = match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" => "text/javascript",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    ("200 OK", mime, bytes)
}
