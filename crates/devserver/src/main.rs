//! `vaultbook-devserver <vault> [port] [progress file]`: the reader in a browser. Development only.

use std::{fs, path::Path, sync::Arc, thread, time::Instant};

use anyhow::{Context, Result};
use tiny_http::{Header, Method, Request, Response, Server};
use vaultbook_core::{api::Api, source::Files};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let vault = args.first().context("usage: vaultbook-devserver <vault> [port] [progress file]")?;
    let port = args.get(1).map_or("4180", String::as_str);

    let start = Instant::now();
    let mut files = Files::from_dir(Path::new(vault))?;
    if files.config.is_none() {
        files.config = Some(fs::read_to_string(format!("{ROOT}/books/bioinformatics.toml"))?);
    }
    let api = Arc::new(Api::open(files, args.get(2).map(Path::new))?);
    println!("book ready in {:?}", start.elapsed());
    let start = Instant::now();
    api.warm_up()?;
    println!("search ready in {:?}", start.elapsed());

    let server = Arc::new(
        Server::http(format!("127.0.0.1:{port}")).map_err(|e| anyhow::anyhow!("cannot listen on port {port}: {e}"))?,
    );
    println!("http://127.0.0.1:{port}");
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (server, api) = (server.clone(), api.clone());
            thread::spawn(move || {
                while let Ok(request) = server.recv() {
                    if let Err(error) = answer(&api, request) {
                        eprintln!("{error:#}");
                    }
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
    Ok(())
}

fn answer(api: &Api, mut request: Request) -> Result<()> {
    if *request.method() == Method::Post {
        let result = serde_json::from_reader(request.as_reader()).context("bad request").and_then(|r| api.call(r));
        let (status, body) = match result {
            Ok(value) => (200, value.to_string()),
            Err(error) => (400, format!("{error:#}")),
        };
        return Ok(
            request.respond(Response::from_string(body).with_status_code(status).with_header(content_type("json")))?
        );
    }
    let path = request.url().split('?').next().unwrap_or("/").to_owned();
    let path = if path == "/" { "/index.html" } else { &path };
    match fs::read(format!("{ROOT}/ui{path}")) {
        Ok(bytes) if !path.contains("..") => {
            let header = content_type(path.rsplit('.').next().unwrap_or_default());
            request.respond(Response::from_data(bytes).with_header(header))?;
        }
        _ => request.respond(Response::from_string("not found").with_status_code(404))?,
    }
    Ok(())
}

fn content_type(extension: &str) -> Header {
    let mime = match extension {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "woff2" => "font/woff2",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    Header::from_bytes("Content-Type", mime).expect("the header is valid ASCII")
}
