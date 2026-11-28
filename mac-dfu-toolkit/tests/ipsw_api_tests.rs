//! Integration tests for IPSW catalog JSON parsing, HTTP error handling, and timeouts.

use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::ipsw::CatalogSigningStatus;
use mac_dfu_toolkit::services::ipsw_api::{
    fetch_ipsw_catalog_from_url, is_verified_apple_cdn, parse_ipsw_catalog_json,
};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

#[test]
fn test_valid_ipsw_json_parsing() {
    let sample = r#"{
        "name": "Mac mini (M1, Late 2020)",
        "identifier": "Macmini9,1",
        "firmwares": [
            {
                "identifier": "Macmini9,1",
                "version": "15.8.3",
                "buildid": "24G100",
                "releasedate": "2026-09-10T17:00:00Z",
                "filesize": 19000000000,
                "signed": true,
                "sha256sum": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "url": "https://updates.cdn-apple.com/2026/UniversalMac_15.8.3_24G100_Restore.ipsw"
            },
            {
                "identifier": "Macmini9,1",
                "version": "27.2.1",
                "buildid": "26B131",
                "releasedate": "2026-11-09T17:00:00Z",
                "filesize": 25595954706,
                "signed": true,
                "url": "https://updates.cdn-apple.com/2026/UniversalMac_27.2.1_26B131_Restore.ipsw"
            }
        ]
    }"#;

    let res = parse_ipsw_catalog_json(
        sample,
        "Macmini9,1",
        "https://api.ipsw.me/v4/device/Macmini9,1",
    )
    .unwrap();
    assert_eq!(res.model_identifier, "Macmini9,1");
    assert_eq!(res.entries.len(), 2);
    // Sorted newest first
    assert_eq!(res.entries[0].version, "27.2.1");
    assert_eq!(
        res.entries[0].signing_status,
        CatalogSigningStatus::SignedCatalogReported
    );
    assert!(res.entries[0].is_apple_cdn);
}

#[test]
fn test_invalid_json_rejected() {
    let err = parse_ipsw_catalog_json("{not valid json", "Macmini9,1", "https://example.test")
        .unwrap_err();
    assert!(matches!(err, AppError::MalformedJson(_)));
}

#[test]
fn test_missing_fields_rejected() {
    let missing_id = r#"{"name": "Mac mini", "firmwares": []}"#;
    let err =
        parse_ipsw_catalog_json(missing_id, "Macmini9,1", "https://example.test").unwrap_err();
    assert!(matches!(err, AppError::MissingMetadata(_)));

    let missing_url = r#"{
        "identifier": "Macmini9,1",
        "firmwares": [{"version": "15.1", "buildid": "24B83"}]
    }"#;
    let err2 =
        parse_ipsw_catalog_json(missing_url, "Macmini9,1", "https://example.test").unwrap_err();
    assert!(matches!(err2, AppError::MissingMetadata(_)));
}

#[test]
fn test_empty_firmware_list_rejected() {
    let empty = r#"{"identifier": "Macmini9,1", "firmwares": []}"#;
    let err = parse_ipsw_catalog_json(empty, "Macmini9,1", "https://example.test").unwrap_err();
    assert!(matches!(err, AppError::EmptyFirmwareList(_)));
}

#[test]
fn test_apple_cdn_validation() {
    assert!(is_verified_apple_cdn(
        "https://updates.cdn-apple.com/foo/bar.ipsw"
    ));
    assert!(!is_verified_apple_cdn(
        "http://updates.cdn-apple.com/foo/bar.ipsw"
    ));
    assert!(!is_verified_apple_cdn(
        "https://untrusted.example.org/bar.ipsw"
    ));
}

#[tokio::test]
async fn test_http_error_and_timeout_handling() {
    // 1. Local mock server returning HTTP 503
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            let _ =
                stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
        }
    });

    let url = format!("http://{addr}/v4/device/Macmini9,1");
    let err = fetch_ipsw_catalog_from_url(&url, "Macmini9,1", 5)
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::HttpStatus { status: 503, .. }));
    let _ = handle.join();

    // 2. Local mock server that stalls beyond 1s timeout
    let slow_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow_addr = slow_listener.local_addr().unwrap();
    let slow_handle = thread::spawn(move || {
        if let Ok((_stream, _)) = slow_listener.accept() {
            thread::sleep(Duration::from_secs(3));
        }
    });

    let slow_url = format!("http://{slow_addr}/v4/device/Macmini9,1");
    let timeout_err = fetch_ipsw_catalog_from_url(&slow_url, "Macmini9,1", 1)
        .await
        .unwrap_err();
    assert!(matches!(timeout_err, AppError::NetworkTimeout { .. }));
    let _ = slow_handle.join();
}
