//! The checked-in bytes against the relay's own encoder and decoder.
//! `conformance.rs` replays the same bytes against the game's code.

mod common;

use common::{hex, Fixtures};
use serde_json::Value;
use uprising_relay::protocol::{frame, read, FromRoom, Mac, Member, ToRoom, VERSION};

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

fn mac(value: &Value) -> Mac {
    hex(value).try_into().unwrap()
}

fn to_room(message: &Value) -> ToRoom {
    match message["type"].as_str().unwrap() {
        "Hello" => ToRoom::Hello {
            version: message["version"].as_u64().unwrap() as u32,
            nickname: text(&message["nickname"]),
            password: text(&message["password"]),
        },
        "Playing" => ToRoom::Playing(text(&message["game"])),
        "Packet" => ToRoom::Packet {
            to: mac(&message["to"]),
            body: hex(&message["body"]),
        },
        other => panic!("no message {other}"),
    }
}

fn from_room(message: &Value) -> FromRoom {
    match message["type"].as_str().unwrap() {
        "Welcome" => FromRoom::Welcome {
            mac: mac(&message["mac"]),
            name: text(&message["name"]),
        },
        "Refused" => FromRoom::Refused(text(&message["reason"])),
        "Members" => FromRoom::Members(
            message["members"]
                .as_array()
                .unwrap()
                .iter()
                .map(|member| Member {
                    nickname: text(&member["nickname"]),
                    mac: mac(&member["mac"]),
                    game: text(&member["game"]),
                })
                .collect(),
        ),
        "Packet" => FromRoom::Packet {
            from: mac(&message["from"]),
            body: hex(&message["body"]),
        },
        other => panic!("no message {other}"),
    }
}

#[test]
fn every_message_encodes_and_decodes_to_its_bytes() {
    let fixtures = Fixtures::load().0;
    assert_eq!(fixtures["protocol_version"], VERSION);
    for fixture in fixtures["frames"].as_array().unwrap() {
        let name = &fixture["name"];
        let bytes = hex(&fixture["frame"]);
        let message = &fixture["message"];
        if fixture["direction"] == "to_room" {
            let message = to_room(message);
            assert_eq!(frame(&message).unwrap(), bytes, "{name}");
            assert!(
                read::<ToRoom>(&mut &bytes[..]).unwrap() == message,
                "{name}"
            );
        } else {
            let message = from_room(message);
            assert_eq!(frame(&message).unwrap(), bytes, "{name}");
            assert!(
                read::<FromRoom>(&mut &bytes[..]).unwrap() == message,
                "{name}"
            );
        }
    }
}

#[test]
fn invalid_frames_do_not_decode() {
    for fixture in Fixtures::load().0["invalid"].as_array().unwrap() {
        let bytes = hex(&fixture["frame"]);
        assert!(
            read::<ToRoom>(&mut &bytes[..]).is_err(),
            "{}",
            fixture["name"]
        );
    }
}
