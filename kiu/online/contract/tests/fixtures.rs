//! Every fixture against the schema, and against the Rust types both ways.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use uprising_contract::*;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v1")
}

fn load(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn fixtures() -> Vec<Value> {
    let files = std::fs::read_dir(folder().join("fixtures")).unwrap();
    files.map(|file| load(file.unwrap().path())).collect()
}

fn validate(schema: &Value, definition: &str, value: &Value) -> Result<(), String> {
    assert!(
        !schema["$defs"][definition].is_null(),
        "no schema {definition}"
    );
    let wanted = json!({ "$ref": format!("#/$defs/{definition}"), "$defs": schema["$defs"] });
    let validator = jsonschema::validator_for(&wanted).unwrap();
    let problems: Vec<_> = validator
        .iter_errors(value)
        .map(|problem| format!("{}: {problem}", problem.instance_path))
        .collect();
    problems.is_empty().then_some(()).ok_or(problems.join("\n"))
}

/// Parses and writes it again, so a field the type lacks shows too.
fn same<T: DeserializeOwned + Serialize>(value: &Value) {
    let parsed: T =
        serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e}: {value}"));
    assert_eq!(&serde_json::to_value(parsed).unwrap(), value);
}

#[test]
fn every_fixture_fits_its_schema() {
    let schema = load(folder().join("schema.json"));
    assert_eq!(schema["version"], CONTRACT_VERSION);
    for fixture in fixtures() {
        let operation = fixture["operation"].as_str().unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let what = format!("{operation} {}", case["name"]);
            if !case["request"].is_null() {
                validate(&schema, &format!("{operation}Request"), &case["request"])
                    .unwrap_or_else(|problem| panic!("{what} request\n{problem}"));
            }
            let answer = if case["status"] == 200 {
                format!("{operation}Response")
            } else {
                "Error".to_owned()
            };
            validate(&schema, &answer, &case["response"])
                .unwrap_or_else(|problem| panic!("{what} response\n{problem}"));
        }
    }
}

#[test]
fn every_fixture_fits_its_type() {
    for fixture in fixtures() {
        for case in fixture["cases"].as_array().unwrap() {
            let (request, response) = (&case["request"], &case["response"]);
            if case["status"] != 200 {
                same::<ErrorResponse>(response);
                let error: ErrorResponse = serde_json::from_value(response.clone()).unwrap();
                assert_eq!(
                    case["status"],
                    error.error.code.status(),
                    "{}",
                    case["name"]
                );
            }
            macro_rules! types {
                ($request:ty, $response:ty) => {{
                    if !request.is_null() {
                        same::<$request>(request);
                    }
                    if case["status"] == 200 {
                        same::<$response>(response);
                    }
                }};
            }
            match fixture["operation"].as_str().unwrap() {
                "Create" => types!(CreateRequest, CreateResponse),
                "List" => types!(Done, ListResponse),
                "ResolveInvite" => types!(ResolveInviteRequest, ResolveInviteResponse),
                "Reserve" => types!(ReserveRequest, ReserveResponse),
                "Join" => types!(JoinRequest, AdmissionResponse),
                "Reconnect" => types!(Done, AdmissionResponse),
                "Leave" | "SignOut" => types!(Done, Done),
                "SeatRoom" => types!(Done, RoomResponse),
                "CreateInvite" => types!(CreateInviteRequest, CreateInviteResponse),
                "RevokeInvite" => types!(RevokeInviteRequest, RoomResponse),
                "TransferHost" | "RemoveMember" => types!(PlayerRequest, RoomResponse),
                "StartSignIn" => types!(StartSignInRequest, StartSignInResponse),
                "FinishSignIn" => types!(FinishSignInRequest, FinishSignInResponse),
                "Account" => types!(Done, AccountResponse),
                "Unlink" => types!(UnlinkRequest, AccountResponse),
                "Service" => types!(Done, ServiceResponse),
                "Communities" => types!(Done, CommunitiesResponse),
                "Directory" => types!(DirectoryRequest, DirectoryResponse),
                "QuickJoin" => types!(QuickJoinRequest, QuickJoinResponse),
                "ReserveGroup" => types!(ReserveGroupRequest, GroupResponse),
                "RoomSettings" => types!(RoomSettingsRequest, RoomResponse),
                "Party" => types!(PartyRequest, PartyResponse),
                "ResolveParty" => types!(ResolvePartyRequest, ResolvePartyResponse),
                "ListInvites" => types!(Done, ListInvitesResponse),
                "RotateInvite" => types!(RevokeInviteRequest, CreateInviteResponse),
                "InviteFriend" => types!(FriendRequest, SentInvitation),
                "StartRound" => types!(Done, RoomResponse),
                "ReportRound" => types!(ReportRoundRequest, ReportRoundResponse),
                "Friends" => types!(Done, FriendsResponse),
                "RequestFriend" => types!(RequestFriendRequest, RequestFriendResponse),
                "AnswerFriend" => types!(AnswerFriendRequest, Done),
                "RemoveFriend" => types!(FriendRequest, Done),
                "DiscoverFriends" => types!(DiscoverFriendsRequest, DiscoverFriendsResponse),
                "Presence" => types!(Done, Done),
                "Invitations" => types!(Done, InvitationsResponse),
                "DeclineInvitation" => types!(DeclineInvitationRequest, Done),
                "Blocks" => types!(Done, BlocksResponse),
                "Block" => types!(BlockRequest, Blocked),
                "Unblock" => types!(UnblockRequest, Done),
                "Settings" => types!(SettingsRequest, AccountResponse),
                "DeleteAccount" => types!(DeleteAccountRequest, Done),
                "Standing" => types!(Done, StandingResponse),
                "Appeal" => types!(AppealRequest, Done),
                "Statistics" => types!(Done, StatisticsResponse),
                "StatisticsConsent" => types!(StatisticsConsentRequest, StatisticsResponse),
                "Report" => types!(ReportRequest, ReportResponse),
                "ModReports" => types!(Done, ModReportsResponse),
                "CloseReport" => types!(CloseReportRequest, Done),
                "Suspend" => types!(SuspendRequest, SuspendResponse),
                "Lift" => types!(LiftRequest, Done),
                "ModAppeals" => types!(Done, ModAppealsResponse),
                "DecideAppeal" => types!(DecideAppealRequest, Done),
                "ModFlags" => types!(Done, ModFlagsResponse),
                "SetRole" => types!(SetRoleRequest, Done),
                "Audit" => types!(Done, AuditResponse),
                other => panic!("no types for {other}"),
            }
        }
    }
}

/// The refusals the client has to tell apart are all there, and only the two
/// ways in ever hand out a grant.
#[test]
fn the_cases_that_matter_are_covered() {
    let mut codes = BTreeSet::new();
    let mut granting = BTreeSet::new();
    for fixture in fixtures() {
        for case in fixture["cases"].as_array().unwrap() {
            if let Some(code) = case["response"]["error"]["code"].as_str() {
                codes.insert(code.to_owned());
            }
            if case["response"].to_string().contains(GRANT_PREFIX) {
                granting.insert(fixture["operation"].as_str().unwrap().to_owned());
            }
        }
    }
    for code in ["full", "expired", "denied", "incompatible", "unavailable"] {
        assert!(codes.contains(code), "no fixture for {code}");
    }
    assert_eq!(
        granting.into_iter().collect::<Vec<_>>(),
        ["Join", "Reconnect"]
    );
}

/// Every operation that was added has its fixtures, apart from the first ones.
#[test]
fn additions_are_marked() {
    let schema = load(folder().join("schema.json"));
    let mut added: BTreeSet<_> = strings(schema["additions"].as_array().unwrap());
    let fixtures = fixtures();
    let marked: Vec<_> = fixtures
        .iter()
        .filter(|fixture| fixture["status"] == "addition")
        .map(|fixture| fixture["operation"].clone())
        .collect();
    // three that were there before say more now
    added.extend(["Join", "SeatRoom", "Reserve"].map(str::to_owned));
    assert_eq!(added, strings(&marked));
    assert_eq!(fixtures.len() - marked.len(), 17, "the agreed ones");
}

fn strings(values: &[Value]) -> BTreeSet<String> {
    let texts = values
        .iter()
        .map(|value| value.as_str().unwrap().to_owned());
    texts.collect()
}

/// Plain TCP never leaves the computer.
#[test]
fn only_tls_leads_to_another_host() {
    let schema = load(folder().join("schema.json"));
    let tls = json!({ "transport": "tls", "host": "relay.example", "port": 1, "server_name": "relay.example" });
    validate(&schema, "Endpoint", &tls).unwrap();
    let mut nameless = tls.clone();
    nameless.as_object_mut().unwrap().remove("server_name");
    assert!(validate(&schema, "Endpoint", &nameless).is_err());
    let mut plain = json!({ "transport": "tcp", "host": "127.0.0.1", "port": 1 });
    validate(&schema, "Endpoint", &plain).unwrap();
    plain["host"] = json!("relay.example");
    assert!(validate(&schema, "Endpoint", &plain).is_err());
}

/// Discord takes 2 to 128 characters for each.
#[test]
fn what_discord_gets_fits_and_names_no_address() {
    let schema = load(folder().join("schema.json"));
    let longest = format!("{PARTY_PREFIX}{}.{}", "s".repeat(64), "x".repeat(43));
    assert!(longest.len() <= 128);
    let mut party =
        json!({ "party_id": "g".repeat(64), "humans": 1, "capacity": 6, "joinable": true });
    party["secret"] = json!(longest);
    validate(&schema, "PartyResponse", &party).unwrap();
    for wrong in ["https://rooms.example/x", "kiup1.rooms.example.x", "kiug_x"] {
        party["secret"] = json!(wrong);
        assert!(
            validate(&schema, "PartyResponse", &party).is_err(),
            "{wrong}"
        );
    }
}

/// The check itself works: a wrong body doesn't pass.
#[test]
fn the_schema_refuses_wrong_bodies() {
    let schema = load(folder().join("schema.json"));
    let request = json!({ "uses": 1, "lasts_ms": 3_600_000 });
    validate(&schema, "CreateInviteRequest", &request).unwrap();
    for (field, value) in [
        ("uses", json!(0)),
        ("lasts_ms", json!("soon")),
        ("extra", json!(1)),
    ] {
        let mut wrong = request.clone();
        wrong[field] = value;
        assert!(
            validate(&schema, "CreateInviteRequest", &wrong).is_err(),
            "{field}"
        );
    }
}
