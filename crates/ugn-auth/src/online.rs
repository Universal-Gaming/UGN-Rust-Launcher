use crate::{Identity, normalize_uuid, valid_name};
use serde_json::Value;
use std::{io::Read, time::Duration};

const ENTITLEMENTS: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
const MAX_RESPONSE: u64 = 1024 * 1024;

/// A refusal is authoritative or insufficient proof, rather than an offline allowance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denial {
    InvalidInput,
    InvalidSession,
    DoesNotOwn,
    NoProfile,
    DifferentProfile,
    InvalidResponse,
    ServiceRefused,
}

/// Only these failures may consult a previously verified private owner record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailability {
    Transport,
    Service,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlineOutcome {
    Verified(Identity),
    Denied(Denial),
    Unavailable(Unavailability),
}

fn causes<'a>(
    mut error: &'a (dyn std::error::Error + 'static),
) -> Vec<&'a (dyn std::error::Error + 'static)> {
    let mut chain = Vec::new();
    for _ in 0..16 {
        chain.push(error);
        let next = match error.downcast_ref::<std::io::Error>() {
            Some(io) => io.get_ref().map(|inner| inner as _),
            None => error.source(),
        };
        let Some(next) = next else { break };
        error = next;
    }
    chain
}

fn transient_io(error: &std::io::Error) -> bool {
    if causes(error).iter().any(|e| e.is::<rustls::Error>()) {
        return false;
    }
    matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::NotConnected
            | std::io::ErrorKind::NetworkUnreachable
            | std::io::ErrorKind::HostUnreachable
    )
}

/// A genuine network outage, excluding TLS/certificate, HTTP protocol, proxy and
/// configuration failures. Shared with launcher refresh checks so refusals stay refusals.
pub fn transient_transport(error: &ureq::Transport) -> bool {
    let chain = causes(error);
    if chain.iter().any(|e| e.is::<rustls::Error>()) {
        return false;
    }
    match error.kind() {
        ureq::ErrorKind::Dns => true,
        ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io => chain
            .iter()
            .filter_map(|e| e.downcast_ref::<std::io::Error>())
            .any(transient_io),
        _ => false,
    }
}

/// Verify the actual Minecraft bearer and the identity it belongs to. No environment
/// variable, discovery response or caller-provided URL can replace these endpoints.
/// Redirects are refused so that the bearer is never forwarded to another destination.
pub fn verify_online(access_token: &str, expected_uuid: &str) -> OnlineOutcome {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(10))
        .timeout_write(Duration::from_secs(10))
        .build();
    verify_with(access_token, expected_uuid, |url, token| {
        request(&agent, url, token)
    })
}

fn request(agent: &ureq::Agent, url: &str, token: &str) -> Result<Value, OnlineOutcome> {
    let response = match agent
        .get(url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Accept", "application/json")
        .call()
    {
        Ok(response) | Err(ureq::Error::Status(_, response)) => response,
        Err(ureq::Error::Transport(error)) => {
            return Err(if transient_transport(&error) {
                OnlineOutcome::Unavailable(Unavailability::Transport)
            } else {
                OnlineOutcome::Denied(Denial::ServiceRefused)
            });
        }
    };
    match response.status() {
        200 => {}
        401 | 403 => return Err(OnlineOutcome::Denied(Denial::InvalidSession)),
        404 if url == PROFILE => return Err(OnlineOutcome::Denied(Denial::NoProfile)),
        429 | 500..=599 => return Err(OnlineOutcome::Unavailable(Unavailability::Service)),
        _ => return Err(OnlineOutcome::Denied(Denial::ServiceRefused)),
    }
    let mut bytes = Vec::new();
    if let Err(error) = response
        .into_reader()
        .take(MAX_RESPONSE + 1)
        .read_to_end(&mut bytes)
    {
        return Err(if transient_io(&error) {
            OnlineOutcome::Unavailable(Unavailability::Transport)
        } else {
            OnlineOutcome::Denied(Denial::InvalidResponse)
        });
    }
    if bytes.len() as u64 > MAX_RESPONSE {
        return Err(OnlineOutcome::Denied(Denial::InvalidResponse));
    }
    serde_json::from_slice(&bytes).map_err(|_| OnlineOutcome::Denied(Denial::InvalidResponse))
}

fn verify_with(
    token: &str,
    expected: &str,
    mut get: impl FnMut(&str, &str) -> Result<Value, OnlineOutcome>,
) -> OnlineOutcome {
    let Some(expected) = normalize_uuid(expected) else {
        return OnlineOutcome::Denied(Denial::InvalidInput);
    };
    if token.is_empty() || token.len() > 16 * 1024 || token.bytes().any(|b| b.is_ascii_control()) {
        return OnlineOutcome::Denied(Denial::InvalidInput);
    }
    let entitlement = match get(ENTITLEMENTS, token) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let Some(items) = entitlement.get("items").and_then(Value::as_array) else {
        return OnlineOutcome::Denied(Denial::InvalidResponse);
    };
    if !items.iter().any(|item| {
        matches!(
            item.get("name").and_then(Value::as_str),
            Some("game_minecraft" | "product_minecraft")
        )
    }) {
        return OnlineOutcome::Denied(Denial::DoesNotOwn);
    }
    let profile = match get(PROFILE, token) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let Some(uuid) = profile
        .get("id")
        .and_then(Value::as_str)
        .and_then(normalize_uuid)
    else {
        return OnlineOutcome::Denied(Denial::InvalidResponse);
    };
    if uuid != expected {
        return OnlineOutcome::Denied(Denial::DifferentProfile);
    }
    let Some(name) = profile
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| valid_name(name))
    else {
        return OnlineOutcome::Denied(Denial::InvalidResponse);
    };
    OnlineOutcome::Verified(Identity {
        uuid,
        name: name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UUID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn gameplay_needs_real_entitlement_and_the_same_profile() {
        let run = |items: Value, profile: Value| {
            verify_with("a-real-bearer", UUID, |url, token| {
                assert_eq!(token, "a-real-bearer");
                match url {
                    ENTITLEMENTS => Ok(items.clone()),
                    PROFILE => Ok(profile.clone()),
                    _ => panic!("nonofficial verification endpoint"),
                }
            })
        };
        let owns = json!({"items":[{"name":"product_minecraft"}]});
        let profile = json!({"id":UUID.to_uppercase(),"name":"Owner_1"});
        assert_eq!(
            run(owns.clone(), profile.clone()),
            OnlineOutcome::Verified(Identity {
                uuid: UUID.into(),
                name: "Owner_1".into(),
            })
        );
        assert_eq!(
            run(json!({"items":[]}), profile.clone()),
            OnlineOutcome::Denied(Denial::DoesNotOwn)
        );
        assert_eq!(
            run(
                owns.clone(),
                json!({"id":"00000000000000000000000000000001","name":"Other"})
            ),
            OnlineOutcome::Denied(Denial::DifferentProfile)
        );
        assert_eq!(
            run(owns, json!({"id":UUID,"name":"../Owner"})),
            OnlineOutcome::Denied(Denial::InvalidResponse)
        );
        assert_eq!(
            run(json!({"owns":true}), profile),
            OnlineOutcome::Denied(Denial::InvalidResponse)
        );
    }

    #[test]
    fn denied_and_unavailable_answers_stay_distinct() {
        for answer in [
            OnlineOutcome::Denied(Denial::InvalidSession),
            OnlineOutcome::Denied(Denial::NoProfile),
            OnlineOutcome::Unavailable(Unavailability::Transport),
            OnlineOutcome::Unavailable(Unavailability::Service),
        ] {
            assert_eq!(
                verify_with("bearer", UUID, |_, _| Err(answer.clone())),
                answer
            );
        }
        assert_eq!(
            verify_with("", UUID, |_, _| panic!("empty bearer made a request")),
            OnlineOutcome::Denied(Denial::InvalidInput)
        );
        assert_eq!(
            verify_with("bearer", "not-a-uuid", |_, _| panic!(
                "invalid UUID made a request"
            )),
            OnlineOutcome::Denied(Denial::InvalidInput)
        );
    }

    #[test]
    fn http_refusals_never_become_cached_offline_permission() {
        use std::{io::Write, net::TcpListener};
        for (status, expected) in [
            (401, OnlineOutcome::Denied(Denial::InvalidSession)),
            (403, OnlineOutcome::Denied(Denial::InvalidSession)),
            (302, OnlineOutcome::Denied(Denial::ServiceRefused)),
            (429, OnlineOutcome::Unavailable(Unavailability::Service)),
            (503, OnlineOutcome::Unavailable(Unavailability::Service)),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0; 4096];
                let _ = stream.read(&mut buf).unwrap();
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Length: 2\r\nLocation: http://127.0.0.1:1/leak\r\nConnection: close\r\n\r\n{{}}").unwrap();
            });
            let agent = ureq::AgentBuilder::new().redirects(0).build();
            assert_eq!(
                request(&agent, &format!("http://{address}/test"), "test-secret"),
                Err(expected)
            );
            server.join().unwrap();
        }
    }

    #[test]
    fn certificate_protocol_and_configuration_errors_are_not_offline_permission() {
        for kind in [
            std::io::ErrorKind::TimedOut,
            std::io::ErrorKind::ConnectionReset,
            std::io::ErrorKind::ConnectionRefused,
        ] {
            assert!(transient_io(&std::io::Error::from(kind)));
        }
        for kind in [
            std::io::ErrorKind::InvalidData,
            std::io::ErrorKind::PermissionDenied,
            std::io::ErrorKind::InvalidInput,
            std::io::ErrorKind::UnexpectedEof,
        ] {
            assert!(!transient_io(&std::io::Error::from(kind)));
        }
        let certificate = std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            rustls::Error::InvalidCertificate(rustls::CertificateError::BadEncoding),
        );
        assert!(!transient_io(&certificate));
        let agent = ureq::AgentBuilder::new().build();
        assert!(matches!(
            request(&agent, "not a valid URL", "unused"),
            Err(OnlineOutcome::Denied(Denial::ServiceRefused))
        ));
    }
}
