//! Tries a receiver from the command line.
//!
//!     cargo run -p girens-cast --example cast                   the receivers on the network
//!     cargo run -p girens-cast --example cast -- <receiver> status
//!     cargo run -p girens-cast --example cast -- <receiver> play <url> [<content type>]
//!         [--vtt <url>] [--start <seconds>] [--fmp4] [--for <seconds>]
//!     cargo run -p girens-cast --example cast -- <receiver> stop
//!
//! `<receiver>` is part of its name, or its address. `play` tells what the
//! receiver says while it plays, tries pausing, seeking and the subtitles
//! on the way, and leaves it playing.

use std::net::SocketAddr;
use std::time::Duration;

use girens_cast::{discover, Event, Load, Receiver, TextTrack, DEFAULT_MEDIA_RECEIVER, PORT};

fn option(arguments: &mut Vec<String>, name: &str) -> Option<String> {
    let at = arguments.iter().position(|argument| argument == name)?;
    arguments.remove(at);
    (at < arguments.len()).then(|| arguments.remove(at))
}

fn flag(arguments: &mut Vec<String>, name: &str) -> bool {
    let at = arguments.iter().position(|argument| argument == name);
    at.map(|at| arguments.remove(at)).is_some()
}

fn address_of(receiver: &str) -> Result<SocketAddr, Box<dyn std::error::Error>> {
    if let Ok(address) = receiver.parse::<SocketAddr>() {
        return Ok(address);
    }
    if let Ok(ip) = receiver.parse() {
        return Ok(SocketAddr::new(ip, PORT));
    }
    let wanted = receiver.to_lowercase();
    discover::search(Duration::from_secs(4))?
        .into_iter()
        .find(|found| found.name.to_lowercase().contains(&wanted))
        .map(|found| found.address)
        .ok_or_else(|| format!("no receiver named {receiver}").into())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.is_empty() {
        let found = discover::search(Duration::from_secs(4))?;
        if found.is_empty() {
            println!("no receiver answered");
        }
        for receiver in found {
            println!("{}  {}  ({}, {})", receiver.address, receiver.name, receiver.model, receiver.id);
        }
        return Ok(());
    }
    let vtt = option(&mut arguments, "--vtt");
    let start = option(&mut arguments, "--start").and_then(|start| start.parse().ok()).unwrap_or(0.0);
    let time = option(&mut arguments, "--for").and_then(|time| time.parse().ok()).unwrap_or(30u64);
    let fmp4 = flag(&mut arguments, "--fmp4");

    let address = address_of(&arguments[0])?;
    let (receiver, mut events) = Receiver::connect(address).await?;
    println!("connected to {address}");
    match arguments.get(1).map(String::as_str) {
        Some("status") | None => {
            let status = receiver.status().await?;
            println!("{status:#?}");
            for application in &status.applications {
                let session = receiver.join(application).await?;
                println!("{:#?}", receiver.media_status(&session).await);
            }
        }
        Some("stop") => {
            for application in receiver.status().await?.applications {
                let session = receiver.join(&application).await?;
                receiver.quit(&session).await?;
                println!("stopped {}", application.display_name);
            }
        }
        Some("play") => {
            let url = arguments.get(2).ok_or("play what?")?.clone();
            let guessed = if url.contains(".m3u8") { "application/x-mpegURL" } else { "video/mp4" };
            let content_type = arguments.get(3).cloned().unwrap_or_else(|| guessed.to_string());
            let session = receiver.launch(DEFAULT_MEDIA_RECEIVER).await?;
            println!("the media receiver runs: {session:?}");
            let load = Load {
                url,
                content_type,
                title: Some("Girens".into()),
                subtitle: Some("A trial".into()),
                start,
                text_tracks: vtt
                    .iter()
                    .map(|url| TextTrack {
                        id: 1,
                        url: url.clone(),
                        content_type: "text/vtt".into(),
                        name: "Trial".into(),
                        language: Some("en".into()),
                    })
                    .collect(),
                active_tracks: if vtt.is_some() { vec![1] } else { vec![] },
                hls_segments: fmp4.then(|| "FMP4".to_string()),
                ..Load::default()
            };
            let status = receiver.load(&session, &load).await?;
            println!("loaded: {status:#?}");
            let media = status.media_session_id;

            let told = tokio::spawn(async move {
                while let Some(event) = events.recv().await {
                    match event {
                        Event::Media(statuses) => {
                            for status in statuses {
                                println!(
                                    "  {:?} at {:.1}s, tracks {:?}{}",
                                    status.player_state,
                                    status.current_time,
                                    status.active_track_ids,
                                    status.idle_reason.map(|reason| format!(", idle: {reason}")).unwrap_or_default()
                                );
                            }
                        }
                        Event::Receiver(status) => println!("  receiver: volume {:?}", status.volume),
                        other => println!("  {other:?}"),
                    }
                }
            });
            let third = Duration::from_secs(time / 3);
            tokio::time::sleep(third).await;
            println!("pausing, and on again");
            receiver.pause(&session, media).await?;
            tokio::time::sleep(Duration::from_secs(2)).await;
            receiver.play(&session, media).await?;
            tokio::time::sleep(third).await;
            println!("a minute further, without the subtitles");
            let now = receiver.media_status(&session).await?.map_or(0.0, |status| status.current_time);
            receiver.seek(&session, media, now + 60.0).await?;
            receiver.choose_tracks(&session, media, &[]).await?;
            tokio::time::sleep(third).await;
            println!("{:#?}", receiver.media_status(&session).await?);
            told.abort();
        }
        Some(other) => return Err(format!("unknown: {other}").into()),
    }
    Ok(())
}
