//! Zetlyn: run `zetlyn` in a folder and that folder is the working folder: `data/`, `blocks/`,
//! `models/` and `.keys/` (see `workspace`).
#![recursion_limit = "256"]

/// The version this build shows: Cargo.toml's, or the one it was built as
/// (`ZETLYN_BUILD_VERSION`, e.g. `0.0.3-dev.c436b2f` for a local build of the next release).
pub const VERSION: &str = match option_env!("ZETLYN_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

mod activity;
mod uipage;
#[cfg(windows)]
mod win;
mod backup;
mod autonomy;
mod banner;
mod outcomes;
mod outlook;
mod mscal;
mod corrections;
mod entries;
mod compose;
mod plan;
mod repair;
mod skills;
mod contracts;
mod starts;
mod bank;
mod sovereign;
mod meet;
mod shared;
mod browser;
mod websites;
mod cases;
mod catalog;
mod talk;
mod blockapps;
mod blocks;
mod briefing;
mod builder;
mod calendar;
mod clock;
mod connections;
mod conversations;
mod devices;
mod domain;
mod effects;
mod export;
mod feed;
mod gcal;
mod flows;
mod folders;
mod ical;
mod llm;
mod gmail;
mod imap;
mod install;
mod cloud;
mod intake;
mod kernel;
mod keys;
mod mail;
mod matters;
mod mcp;
mod model;
mod needs;
mod normalize;
mod ocr;
mod oauth;
mod onboarding;
mod pdftext;
mod scan;
mod turns;
mod uptime;
mod portrait;
mod a2a;
mod archive;
mod access;
mod attention;
mod problems;
mod programs;
mod reader;
mod relief;
mod results;
mod sealed;
mod search;
mod secrets;
mod situation;
mod web;
mod workspace;
mod world;
mod you;

use std::process::ExitCode;

fn main() -> ExitCode {
    // The kernable SDK prints only errors, unless KERNABLE_LOG says otherwise: Zetlyn shows its
    // own start screen instead of the list of workers and listeners.
    if std::env::var_os("KERNABLE_LOG").is_none() {
        // SAFETY: set before any thread starts.
        unsafe { std::env::set_var("KERNABLE_LOG", "error") };
    }
    match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt.block_on(run()),
        Err(e) => {
            eprintln!("zetlyn: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Opened as the app (Zetlyn.app, from install.sh): start Zetlyn's login item, open the browser.
    if install::opened_as_app(&args) {
        return if install::open_app().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["serve"] => serve().await,
        ["mail", "accounts"] => mail::print_accounts().await,
        ["pdf-text", file] => pdf_text(file),
        ["scan-mail", folder] => scan::run(folder, 500).await,
        ["scan-docs", folder, out] => scan::run_docs(folder, out, usize::MAX).await,
        ["scan-docs", folder, out, n] => match n.parse() {
            Ok(n) => scan::run_docs(folder, out, n).await,
            Err(_) => Err(format!("not a count: {n}").into()),
        },
        ["scan-mail", folder, n] => match n.parse() {
            Ok(n) => scan::run(folder, n).await,
            Err(_) => Err(format!("not a count: {n}").into()),
        },
        ["relay"] => zetlyn_relay::server::run(None, None).await,
        ["relay", port] => zetlyn_relay::server::run(Some(port), None).await,
        ["relay", port, dir] => zetlyn_relay::server::run(Some(port), Some(dir)).await,
        ["restore", file] => backup::restore_cli(file).await,
        ["open", file, folder] => backup::open_cli(file, folder).await,
        ["block", "pack", src] => blockapps::pack_cli(src, None).await,
        ["block", "pack", src, out] => blockapps::pack_cli(src, Some(out)).await,
        // The installer runs this to see that the program runs on this computer at all.
        ["--version"] | ["version"] => {
            println!("zetlyn {}", crate::VERSION);
            Ok(())
        }
        ["help"] | ["--help"] | ["-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("unknown command\n\n{USAGE}").into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("zetlyn: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  zetlyn                 start in the current folder (the working folder); the app is then at
                         http://127.0.0.1:7240
  zetlyn mail accounts   list the accounts and mailboxes of the Mail app (read-only)
  zetlyn pdf-text FILE   print the text Zetlyn reads from a PDF
  zetlyn scan-mail FOLDER [COUNT]
                         an experiment: the local model reads COUNT random mails of the Mail
                         app (500) into fixed fields, written to FOLDER/results.jsonl; reads
                         the Mail app only
  zetlyn scan-docs FOLDER OUT [COUNT]
                         the same for the PDFs and pictures in FOLDER (text recognition for
                         scans if its models are downloaded); reads FOLDER only
  zetlyn relay [PORT] [FOLDER]
                         run the relay for public agents (what zetlyn.com runs): profiles,
                         a directory, requests and answers kept sealed; no model, no key of
                         anyone's; 7600, ./relay
  zetlyn restore BACKUP  restore a backup (zetlyn-backup-….zbk) into the current folder, which must
                         be empty; asks for the recovery key (or ZETLYN_RECOVERY_KEY)
  zetlyn open BACKUP FOLDER
                         open a backup's readable copy into FOLDER (new or empty): your world as
                         Markdown and JSON, your documents as their files; asks for the recovery
                         key; needs no Zetlyn running
  zetlyn block pack PROJECT [PACKAGE]
                         build a block app's Rust project into a package (block.json, bin/,
                         source/) that Zetlyn installs; Zetlyn never compiles on its own";

async fn serve() -> Result<(), kernable::BoxError> {
    let ws = workspace::Workspace::here()?;
    // A backup chosen in the app goes into place before the kernel starts.
    match backup::restore_pending(&ws.root).await {
        Ok(true) => println!("restored the backup you chose"),
        Ok(false) => {}
        Err(e) => eprintln!("the backup you chose could not be restored ({e}); this Zetlyn is as it was"),
    }
    let kernel = kernel::Kernel::start(&ws).await?;
    let _ = blockapps::PLACE.set(blockapps::Place {
        blocks: ws.blocks_dir(),
        keys: ws.keys_dir().join("blocks"),
        kernel_url: kernel.url.clone(),
        seed: kernel.seed,
    });
    let zetlyn = domain::connect(&ws, &kernel).await?;
    backup::init(&ws.root, &kernel)?;
    sealed::init(&kernel.seed);
    portrait::init(&kernel.seed);
    devices::init(&kernel.seed, &ws.data_dir());
    a2a::init(&kernel.seed, std::env::var("ZETLYN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(7240));
    secrets::init(&ws.data_dir());
    llm::init(&ws.models_dir());
    search::open(&ws.data_dir(), &ws.models_dir())?;
    normalize::set_log(&ws.data_dir());
    situation::set_dir(&ws.data_dir());
    archive::set_dir(&ws.data_dir());
    corrections::set_dir(&ws.data_dir());
    entries::set_dir(&ws.data_dir());
    repair::set_dir(&ws.data_dir());
    skills::set_dir(&ws.data_dir());
    compose::set_dir(&ws.data_dir());
    starts::set_dir(&ws.data_dir());
    bank::set_dir(&ws.data_dir());
    sovereign::set_dir(&ws.data_dir());
    meet::set_dir(&ws.data_dir());
    shared::set_dir(&ws.data_dir());
    websites::set_dir(&ws.data_dir());
    cases::set_dir(&ws.data_dir());
    browser::set_dir(&ws.root_dir());
    outcomes::set_dir(&ws.data_dir());
    uptime::set_dir(&ws.data_dir());
    let started = domain::first_start(&zetlyn).await?;
    access::load(&zetlyn, started).await?;
    if let Err(e) = blockapps::start_all(&zetlyn, started).await {
        eprintln!("block apps: {e}");
    }
    domain::register_flows(&zetlyn, started).await?;
    let _ = web::KERNEL_UI.set(kernel.ui.clone());
    let addr = web::serve(zetlyn.clone()).await?;
    start_screen(&ws, &kernel, &zetlyn, addr).await;
    activity::started();
    intake::start(domain::card("intake"));
    ical::start(domain::card("intake"));
    gcal::start(domain::card("intake"));
    mscal::start(domain::card("intake"));
    meet::start();
    shared::start();
    folders::start(domain::card("intake"));
    blocks::start_schedules(zetlyn.clone());
    search::start(zetlyn.clone());
    flows::start_clean_up(zetlyn.clone());
    problems::start(zetlyn.clone());
    situation::start(zetlyn.clone());
    a2a::start(domain::card("a2a"));
    portrait::start(domain::card("portrait"));
    backup::start(zetlyn.clone());
    uptime::start(zetlyn.clone());
    devices::start(zetlyn.clone());
    matters::start(zetlyn.clone());
    // Reading your archive goes on where it was, if you agreed and it is not through (M1 1.3).
    archive::resume(zetlyn.clone());
    until_stopped().await?;
    println!("\nstopping Zetlyn…");
    // Today's reads of each connection go into its log so far.
    activity::flush(&zetlyn).await;
    blockapps::stop_all();
    // The built-in model gives its GPU memory back first (llama.cpp aborts otherwise while exiting).
    let _ = tokio::task::spawn_blocking(llm::shutdown).await;
    kernel.stop().await;
    println!("stopped.");
    Ok(())
}

/// Waits until Zetlyn is asked to stop: Ctrl+C, SIGTERM (macOS, systemd), Stop in Settings; on
/// Windows also Ctrl+Break, the window closed, logging off and shutting down (Windows gives about
/// 5 s then: the kernel, in the same console, gets the same and stops itself as well).
async fn until_stopped() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
            _ = install::STOP.notified() => {}
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows as w;
        let (mut brk, mut close, mut logoff, mut shutdown) = (w::ctrl_break()?, w::ctrl_close()?, w::ctrl_logoff()?, w::ctrl_shutdown()?);
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = brk.recv() => {}
            _ = close.recv() => {}
            _ = logoff.recv() => {}
            _ = shutdown.recv() => {}
            _ = install::STOP.notified() => {}
        }
    }
    Ok(())
}

/// The start screen: the logo and what you need to know.
async fn start_screen(ws: &workspace::Workspace, kernel: &kernel::Kernel, z: &domain::Zetlyn, addr: std::net::SocketAddr) {
    use banner::Line;
    let o = domain::overview(z).await.unwrap_or_default();
    let kernable = tokio::process::Command::new(std::env::var("ZETLYN_KERNEL").unwrap_or_else(|_| "kernable".into()))
        .arg("--version")
        .output()
        .await
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).split_whitespace().take(2).collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let mut lines = vec![
        Line::Title("Zetlyn".into(), format!("{} · Give it to Zetlyn. Get on with your life.", crate::VERSION)),
        Line::Blank,
        Line::Field("open", format!("http://{addr}")),
        Line::Field("folder", ws.root.display().to_string()),
        Line::Field("kernel", format!("{} · {kernable}", kernel.url)),
        Line::Field("kernel UI", kernel.ui.clone()),
    ];
    let mandates = o["mandates"].as_object().map(|m| m.len()).unwrap_or(0);
    let waiting: u64 = o["mandates"].as_object().map(|m| m.values().filter_map(|x| x["waiting"].as_u64()).sum()).unwrap_or(0);
    if waiting > 0 {
        lines.push(Line::Needs("mandates", format!("{mandates} · {waiting} waiting for you")));
    } else {
        lines.push(Line::Field("mandates", if mandates == 0 { "none yet".into() } else { mandates.to_string() }));
    }
    let apps = blockapps::list(z).await.map(|a| a.iter().filter(|x| x.approved.is_some()).count()).unwrap_or(0);
    lines.push(Line::Field("blocks", format!("{} built in · {apps} block app(s)", flows::built_ins().len())));
    let problems = problems::list(z, None).await.map(|p| p.len()).unwrap_or(0);
    if problems > 0 {
        lines.push(Line::Needs("problems", format!("{problems} · http://{addr}/problems")));
    }
    lines.push(Line::Blank);
    lines.push(Line::Hint("Ctrl+C stops Zetlyn, its kernel and its block apps.".into()));
    banner::print(&lines);
}

fn pdf_text(file: &str) -> Result<(), kernable::BoxError> {
    match pdftext::extract(std::fs::read(file)?)? {
        pdftext::Text::Some(t) => print!("{t}"),
        pdftext::Text::None => println!("(no text: probably a scan)"),
    }
    Ok(())
}
