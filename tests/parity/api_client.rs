use confluence_to_markdown::config::{ApiDetails, AppConfig, AuthConfig, credential_for};
use confluence_to_markdown::confluence::{ConfluenceClient, ConfluenceRef};

use crate::http::{MockHttpResponse, MockHttpServer};

#[test]
fn api_client_inventory_preserves_source_metadata() {
    crate::metadata::assert_area_has_cases("api-client");
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/api_client.rs");
}

#[test]
fn parses_upstream_confluence_path_cases() {
    let cases = [
        (
            "https://company.atlassian.net/wiki/spaces/SPACEKEY",
            Some(("SPACEKEY", None, None)),
        ),
        (
            "https://company.atlassian.net/wiki/spaces/SPACEKEY/pages/123456789/Page+Title",
            Some(("SPACEKEY", Some("123456789"), Some("Page Title"))),
        ),
        (
            "https://company.atlassian.net/wiki/spaces/SPACEKEY/pages/sddssd/Page+Title",
            None,
        ),
        (
            "https://company.atlassian.net/wiki/spaces/SPACEKEY/overview",
            Some(("SPACEKEY", None, None)),
        ),
        (
            "https://api.atlassian.com/ex/confluence/CLOUDID/wiki/spaces/SPACEKEY/pages/123456789/Page+Title",
            Some(("SPACEKEY", Some("123456789"), Some("Page Title"))),
        ),
        (
            "/ex/confluence/1232132-12312312-21321332/wiki/spaces/SPACEKEY/pages/123456789",
            Some(("SPACEKEY", Some("123456789"), None)),
        ),
        (
            "https://confluence.company.com/display/SPACEKEY/Page+Title",
            Some(("SPACEKEY", None, Some("Page Title"))),
        ),
        (
            "https://confluence.company.com/SPACEKEY/Page+Title",
            Some(("SPACEKEY", None, Some("Page Title"))),
        ),
        (
            "/display/SPACEKEY/Page+Title",
            Some(("SPACEKEY", None, Some("Page Title"))),
        ),
        ("/SPACEKEY", Some(("SPACEKEY", None, None))),
        (
            "/spaces/SPACEKEY/pages/123456789/Page+Title",
            Some(("SPACEKEY", Some("123456789"), Some("Page Title"))),
        ),
    ];

    for (raw, expected) in cases {
        let actual = ConfluenceRef::parse_path(raw);
        match expected {
            Some((space_key, page_id, page_title)) => {
                let actual = actual.unwrap_or_else(|| panic!("{raw} should parse"));
                assert_eq!(actual.space_key.as_deref(), Some(space_key), "{raw}");
                assert_eq!(actual.page_id.as_deref(), page_id, "{raw}");
                assert_eq!(actual.page_title.as_deref(), page_title, "{raw}");
            }
            None => assert!(actual.is_none(), "{raw} should not parse"),
        }
    }
}

#[test]
fn auth_lookup_matches_context_paths_without_false_gateway_matches() {
    for (stored_key, lookup_url) in [
        (
            "https://host.example.com",
            "https://host.example.com/confluence",
        ),
        (
            "https://host.example.com",
            "https://host.example.com/confluence/spaces/KEY",
        ),
        (
            "https://host.example.com/confluence",
            "https://host.example.com/confluence/spaces/KEY/pages/123",
        ),
        (
            "https://host.example.com:8443",
            "https://host.example.com:8443/confluence",
        ),
    ] {
        let auth = auth_config(stored_key);
        assert!(
            credential_for(&auth, lookup_url).is_some(),
            "{stored_key} should match {lookup_url}"
        );
    }

    for (stored_key, lookup_url) in [
        (
            "https://other.example.com",
            "https://host.example.com/confluence",
        ),
        (
            "https://host.example.com:8080",
            "https://host.example.com:9090/confluence",
        ),
        (
            "https://api.atlassian.com/ex/confluence/CLOUD1",
            "https://api.atlassian.com/ex/confluence/CLOUD2/wiki/spaces/KEY",
        ),
        (
            "https://host.example.com/confluence",
            "https://host.example.com/jira/spaces/KEY",
        ),
        (
            "https://host.example.com/confluence",
            "https://host.example.com/spaces/KEY",
        ),
        (
            "https://host.example.com:8080/confluence",
            "http://host.example.com:8080/confluence/spaces/KEY",
        ),
    ] {
        let auth = auth_config(stored_key);
        assert!(
            credential_for(&auth, lookup_url).is_none(),
            "{stored_key} should not match {lookup_url}"
        );
    }
}

#[tokio::test]
async fn confluence_session_login_requires_cookie_response() {
    let server = MockHttpServer::respond_once("HTTP/1.1 200 OK", &[], "<html>login</html>");
    let client = ConfluenceClient::new(AppConfig {
        auth: AuthConfig {
            default_confluence: Some(ApiDetails {
                username: "user@example.test".to_string(),
                api_token: "password".to_string(),
                pat: String::new(),
                session_login: true,
            }),
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    })
    .expect("create Confluence client for test");
    let url = format!("{}/spaces/SPACE/pages/123/Page+Title", server.base_url());

    let error = client
        .page_from_url(&url)
        .await
        .expect_err("login without a cookie must fail");

    server.join();
    assert!(error.to_string().contains("session cookie"));
}

#[tokio::test]
async fn confluence_session_login_accepts_cookie_from_redirect_chain() {
    let page_body = r#"{
        "id": "123",
        "title": "Page Title",
        "space": {"key": "SPACE"},
        "body": {"storage": {"value": "<p>Hello</p>"}},
        "ancestors": []
    }"#;
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 302 Found",
            &[
                ("set-cookie", "JSESSIONID=session-redirect; Path=/"),
                ("location", "/welcome.action"),
            ],
            "",
        ),
        MockHttpResponse::new("HTTP/1.1 200 OK", &[], ""),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_body,
        ),
    ]);
    let client = ConfluenceClient::new(AppConfig {
        auth: AuthConfig {
            default_confluence: Some(ApiDetails {
                username: "user@example.test".to_string(),
                api_token: "password".to_string(),
                pat: String::new(),
                session_login: true,
            }),
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    })
    .expect("create Confluence client for test");
    let url = format!("{}/spaces/SPACE/pages/123/Page+Title", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("redirected login with cookie succeeds");

    assert_eq!(page.id, "123");
    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /dologin.action "));
    assert!(requests[1].starts_with("GET /welcome.action "));
    assert!(requests[2].starts_with("GET /rest/api/content/123?"));
    assert!(
        requests[2]
            .to_ascii_lowercase()
            .contains("cookie: jsessionid=session-redirect")
    );
}

#[tokio::test]
async fn confluence_response_errors_are_returned_to_callers() {
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 404 Not Found",
        &[("content-type", "application/json")],
        r#"{"message":"missing"}"#,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!("{}/spaces/SPACE/pages/123/Page+Title", server.base_url());

    let error = client
        .page_from_url(&url)
        .await
        .expect_err("404 response must fail");

    server.join();
    assert!(error.to_string().contains("404"));
}

#[tokio::test]
async fn confluence_session_login_uses_http_client_cookie_store() {
    let page_body = r#"{
        "id": "123",
        "title": "Page Title",
        "space": {"key": "SPACE"},
        "body": {"storage": {"value": "<p>Hello</p>"}},
        "version": {"number": 7},
        "ancestors": [],
        "_links": {"webui": "/display/SPACE/Page+Title"}
    }"#;
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("set-cookie", "JSESSIONID=session-123; Path=/")],
            "",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_body,
        ),
    ]);
    let client = ConfluenceClient::new(AppConfig {
        auth: AuthConfig {
            default_confluence: Some(ApiDetails {
                username: "user@example.test".to_string(),
                api_token: "password".to_string(),
                pat: String::new(),
                session_login: true,
            }),
            ..AuthConfig::default()
        },
        ..AppConfig::default()
    })
    .expect("create Confluence client for test");
    let url = format!("{}/spaces/SPACE/pages/123/Page+Title", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    assert_eq!(page.id, "123");
    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("POST /dologin.action "));
    assert!(requests[0].contains("os_username=user%40example.test"));
    assert!(requests[0].contains("os_password=password"));
    assert!(requests[1].starts_with("GET /rest/api/content/123?"));
    assert!(
        requests[1]
            .to_ascii_lowercase()
            .contains("cookie: jsessionid=session-123")
    );
}

#[tokio::test]
async fn server_context_path_is_preserved_for_api_requests() {
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        r#"{
            "id": "123",
            "title": "Page Title",
            "space": {"key": "SPACE"},
            "body": {"storage": {"value": "<p>Hello</p>"}},
            "ancestors": []
        }"#,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!(
        "{}/confluence/spaces/SPACE/pages/123/Page+Title",
        server.base_url()
    );

    client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("GET /confluence/rest/api/content/123?"));
}

fn auth_config(key: &str) -> AuthConfig {
    AuthConfig {
        confluence: [(key.to_string(), credentials())].into(),
        default_confluence: None,
    }
}

fn credentials() -> ApiDetails {
    ApiDetails {
        username: "user".to_string(),
        api_token: "token".to_string(),
        pat: String::new(),
        session_login: false,
    }
}
