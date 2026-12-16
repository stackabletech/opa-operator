use std::{collections::HashMap, path::Path};

use hyper::StatusCode;
use serde::Deserialize;
use snafu::{OptionExt, ResultExt, Snafu};
use stackable_opa_operator::crd::user_info_fetcher::v1alpha2;
use stackable_operator::crd::authentication::oidc;

use crate::{
    UserInfo, UserInfoRequest, http_error,
    utils::{self, http::send_json_request, url::UrlExt as _},
};

#[derive(Snafu, Debug)]
pub enum Error {
    #[snafu(display("failed to get access_token"))]
    AccessToken { source: crate::utils::http::Error },

    #[snafu(display("failed to search for user"))]
    SearchForUser { source: crate::utils::http::Error },

    #[snafu(display("unable to find user with id {user_id:?}"))]
    UserNotFoundById {
        source: crate::utils::http::Error,
        user_id: String,
    },

    #[snafu(display("unable to find user with username {username:?}"))]
    UserNotFoundByName { username: String },

    #[snafu(display("more than one user was returned when there should be one or none"))]
    TooManyUsersReturned,

    #[snafu(display(
        "failed to request groups for user with username {username:?} (user_id: {user_id:?})"
    ))]
    RequestUserGroups {
        source: crate::utils::http::Error,
        username: String,
        user_id: String,
    },

    #[snafu(display("failed to parse OIDC endpoint url"))]
    ParseOidcEndpointUrl { source: oidc::v1alpha1::Error },

    #[snafu(display("failed to construct OIDC endpoint path"))]
    ConstructOidcEndpointPath { source: crate::utils::url::UrlError },

    #[snafu(display("failed to construct the Keycloak URL for user id {user_id:?}"))]
    ConstructUserUrl {
        source: crate::utils::url::UrlError,
        user_id: String,
    },

    #[snafu(display(
        "failed to construct the Keycloak groups URL for user id {user_id:?} returned by Keycloak"
    ))]
    ConstructUserGroupsUrl {
        source: crate::utils::url::UrlError,
        user_id: String,
    },

    #[snafu(display("failed to construct HTTP client"))]
    ConstructHttpClient { source: reqwest::Error },

    #[snafu(display("failed to configure TLS"))]
    ConfigureTls { source: utils::tls::Error },

    #[snafu(display("failed to read client ID from {path:?}"))]
    ReadClientId {
        source: std::io::Error,
        path: String,
    },

    #[snafu(display("failed to read client secret from {path:?}"))]
    ReadClientSecret {
        source: std::io::Error,
        path: String,
    },
}

impl http_error::Error for Error {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::AccessToken { .. } => StatusCode::BAD_GATEWAY,
            Self::SearchForUser { .. } => StatusCode::BAD_GATEWAY,
            Self::UserNotFoundById { .. } => StatusCode::NOT_FOUND,
            Self::UserNotFoundByName { .. } => StatusCode::NOT_FOUND,
            Self::TooManyUsersReturned {} => StatusCode::INTERNAL_SERVER_ERROR,
            Self::RequestUserGroups { .. } => StatusCode::BAD_GATEWAY,
            Self::ParseOidcEndpointUrl { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::ConstructOidcEndpointPath { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::ConstructUserUrl {
                source: crate::utils::url::UrlError::InvalidSegments { .. },
                ..
            } => StatusCode::BAD_REQUEST,
            Self::ConstructUserUrl { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            // The groups URL is built from the user id in Keycloak's own response, so an id that
            // cannot be a path segment is a fault of the backend and not of the caller.
            Self::ConstructUserGroupsUrl {
                source: crate::utils::url::UrlError::InvalidSegments { .. },
                ..
            } => StatusCode::BAD_GATEWAY,
            Self::ConstructUserGroupsUrl { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::ConstructHttpClient { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::ConfigureTls { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::ReadClientId { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::ReadClientSecret { .. } => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

#[derive(Deserialize)]
struct OAuthResponse {
    access_token: String,
}

/// The minimal structure of [UserRepresentation] that is returned by [`/users`][users] and [`/users/{id}`][user-by-id].
/// <div class="warning">Some fields, such as `groups` are never present. See [keycloak/keycloak#20292][issue-20292]</div>
///
/// [users]: https://www.keycloak.org/docs-api/22.0.1/rest-api/index.html#_get_adminrealmsrealmusers
/// [user-by-id]: https://www.keycloak.org/docs-api/22.0.1/rest-api/index.html#_get_adminrealmsrealmusersid
/// [UserRepresentation]: https://www.keycloak.org/docs-api/22.0.1/rest-api/index.html#UserRepresentation
/// [issue-20292]: https://github.com/keycloak/keycloak/issues/20294
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserMetadata {
    id: String,
    username: String,
    #[serde(default)]
    attributes: HashMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroupMembership {
    path: String,
}

/// Keycloak backend with resolved credentials.
///
/// This struct combines the CRD configuration with credentials loaded from the filesystem.
/// Credentials and the HTTP client are initialized once at startup and stored internally.
pub struct ResolvedKeycloakBackend {
    config: v1alpha2::KeycloakBackend,
    client_id: String,
    client_secret: String,
    http_client: reqwest::Client,
}

impl ResolvedKeycloakBackend {
    /// Resolves a Keycloak backend by loading credentials from the filesystem.
    ///
    /// Reads `clientId` and `clientSecret` from the credentials directory and initializes
    /// the HTTP client with appropriate TLS configuration.
    pub async fn resolve(
        config: v1alpha2::KeycloakBackend,
        credentials_dir: &Path,
    ) -> Result<Self, Error> {
        let client_id_path = credentials_dir.join("clientId");
        let client_secret_path = credentials_dir.join("clientSecret");

        let client_id =
            tokio::fs::read_to_string(&client_id_path)
                .await
                .context(ReadClientIdSnafu {
                    path: client_id_path.display().to_string(),
                })?;
        let client_secret = tokio::fs::read_to_string(&client_secret_path)
            .await
            .context(ReadClientSecretSnafu {
                path: client_secret_path.display().to_string(),
            })?;

        let mut client_builder = utils::http::client_builder();
        client_builder = utils::tls::configure_reqwest(&config.tls, client_builder)
            .await
            .context(ConfigureTlsSnafu)?;
        let http_client = client_builder.build().context(ConstructHttpClientSnafu)?;

        Ok(Self {
            config,
            client_id,
            client_secret,
            http_client,
        })
    }

    pub(crate) async fn get_user_info(&self, req: &UserInfoRequest) -> Result<UserInfo, Error> {
        let v1alpha2::KeycloakBackend {
            client_credentials_secret: _,
            admin_realm,
            user_realm,
            hostname,
            port,
            root_path,
            tls,
        } = &self.config;

        // We re-use existent functionality from operator-rs, besides it being a bit of miss-use.
        // Some attributes (such as principal_claim) are irrelevant, and will not be read by the code-flow we trigger.
        let wrapping_auth_provider = oidc::v1alpha1::AuthenticationProvider::new(
            hostname.clone(),
            *port,
            root_path.clone(),
            tls.clone(),
            String::new(),
            Vec::new(),
            None,
        );
        let keycloak_url = wrapping_auth_provider
            .endpoint_url()
            .context(ParseOidcEndpointUrlSnafu)?;
        let token_url = keycloak_url
            .join_safe(&["realms", admin_realm, "protocol", "openid-connect", "token"])
            .context(ConstructOidcEndpointPathSnafu)?;

        let authn = send_json_request::<OAuthResponse>(
            self.http_client
                .post(token_url)
                .basic_auth(&self.client_id, Some(&self.client_secret))
                .form(&[("grant_type", "client_credentials")]),
        )
        .await
        .context(AccessTokenSnafu)?;

        let users_url = keycloak_url
            .join_safe(&["admin", "realms", user_realm, "users"])
            .context(ConstructOidcEndpointPathSnafu)?;

        let user_info = match req {
            UserInfoRequest::UserInfoRequestById(req) => {
                let user_id = req.id.clone();
                let user_url = users_url
                    .join_safe(&[&user_id])
                    .context(ConstructUserUrlSnafu { user_id: &user_id })?;

                send_json_request::<UserMetadata>(
                    self.http_client
                        .get(user_url)
                        .bearer_auth(&authn.access_token),
                )
                .await
                .context(UserNotFoundByIdSnafu { user_id })?
            }
            UserInfoRequest::UserInfoRequestByName(req) => {
                let username = &req.username;

                let users = send_json_request::<Vec<UserMetadata>>(
                    self.http_client
                        .get(users_url.clone())
                        .query(&[("username", username.as_str()), ("exact", "true")])
                        .bearer_auth(&authn.access_token),
                )
                .await
                .context(SearchForUserSnafu)?;

                if users.len() > 1 {
                    return TooManyUsersReturnedSnafu.fail();
                }

                users
                    .first()
                    .cloned()
                    .context(UserNotFoundByNameSnafu { username })?
            }
        };

        let user_id = &user_info.id;
        let groups_url = users_url
            .join_safe(&[user_id, "groups"])
            .context(ConstructUserGroupsUrlSnafu { user_id })?;

        let groups = send_json_request::<Vec<GroupMembership>>(
            self.http_client
                .get(groups_url)
                .bearer_auth(&authn.access_token),
        )
        .await
        .context(RequestUserGroupsSnafu {
            username: user_info.username.clone(),
            user_id: user_info.id.clone(),
        })?;

        Ok(UserInfo {
            id: Some(user_info.id),
            username: Some(user_info.username),
            groups: groups.into_iter().map(|g| g.path).collect(),
            custom_attributes: user_info.attributes,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr as _;

    use stackable_operator::{
        commons::{networking::HostName, tls_verification::TlsClientDetails},
        v2::types::kubernetes::SecretName,
    };
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    use super::*;
    use crate::{
        UserInfoRequestById, UserInfoRequestByName,
        backend::test_mocks::{
            HOSTILE_PATH_USERS, HOSTILE_USERS, assert_looked_up_below, received_lookups,
        },
    };

    const ADMIN_REALM: &str = "master";
    const USER_REALM: &str = "my-realm";
    const USER_ID: &str = "8765-4321-8765-4321";

    /// Builds a backend pointing at `mock_server`, bypassing [`ResolvedKeycloakBackend::resolve`] so
    /// that no credentials have to be read from disk.
    fn backend_for(mock_server: &MockServer) -> ResolvedKeycloakBackend {
        ResolvedKeycloakBackend {
            config: v1alpha2::KeycloakBackend {
                hostname: HostName::from_str(&mock_server.address().ip().to_string()).unwrap(),
                port: Some(mock_server.address().port()),
                root_path: "/".to_owned(),
                tls: TlsClientDetails { tls: None },
                client_credentials_secret: SecretName::from_str("keycloak-credentials").unwrap(),
                admin_realm: ADMIN_REALM.to_owned(),
                user_realm: USER_REALM.to_owned(),
            },
            client_id: "client-id".to_owned(),
            client_secret: "client-secret".to_owned(),
            http_client: reqwest::Client::new(),
        }
    }

    /// Mounts Keycloak's token endpoint, see [`crate::backend::test_mocks::mock_token`].
    async fn mock_token(
        mock_server: &MockServer,
        expires_in: Option<u64>,
        expected_calls: Option<u64>,
    ) {
        crate::backend::test_mocks::mock_token(
            mock_server,
            format!("/realms/{ADMIN_REALM}/protocol/openid-connect/token"),
            expires_in,
            expected_calls,
        )
        .await;
    }

    async fn get_user_info_by_id(
        backend: &ResolvedKeycloakBackend,
        id: &str,
    ) -> Result<UserInfo, super::Error> {
        backend
            .get_user_info(&UserInfoRequest::UserInfoRequestById(UserInfoRequestById {
                id: id.to_owned(),
            }))
            .await
    }

    async fn get_user_info_by_name(
        backend: &ResolvedKeycloakBackend,
        username: &str,
    ) -> Result<UserInfo, super::Error> {
        backend
            .get_user_info(&UserInfoRequest::UserInfoRequestByName(
                UserInfoRequestByName {
                    username: username.to_owned(),
                },
            ))
            .await
    }

    /// A request-supplied id stays one segment under `users/`.
    /// An absolute URL must never replace the host.
    /// And `../` is also not allowed to point the admin token at another endpoint.
    #[tokio::test]
    async fn keycloak_keeps_a_hostile_id_inside_the_users_endpoint() {
        for &user_id in HOSTILE_PATH_USERS {
            let mock_server = MockServer::start().await;
            mock_token(&mock_server, Some(3600), Some(1)).await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(404))
                .mount(&mock_server)
                .await;

            let error = get_user_info_by_id(&backend_for(&mock_server), user_id)
                .await
                .expect_err("Keycloak does not have the user");

            assert!(
                matches!(error, Error::UserNotFoundById { .. }),
                "for {user_id:?} got {error}"
            );
            let users_path = format!("/admin/realms/{USER_REALM}/users/");
            assert_looked_up_below(&mock_server, &users_path, user_id).await;
        }
    }

    /// A request-supplied username stays the value of the `username` query parameter, so it cannot
    /// switch off the exact match or add parameters.
    #[tokio::test]
    async fn keycloak_keeps_a_hostile_username_inside_its_query_parameter() {
        for &username in HOSTILE_USERS {
            let mock_server = MockServer::start().await;
            mock_token(&mock_server, Some(3600), Some(1)).await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
                .mount(&mock_server)
                .await;

            let error = get_user_info_by_name(&backend_for(&mock_server), username)
                .await
                .expect_err("Keycloak does not have the user");

            assert!(
                matches!(error, Error::UserNotFoundByName { .. }),
                "for {username:?} got {error}"
            );
            let lookups = received_lookups(&mock_server).await;
            let [lookup] = lookups.as_slice() else {
                panic!("{username:?} was not looked up exactly once: {lookups:?}");
            };
            let query: Vec<(String, String)> = lookup.url.query_pairs().into_owned().collect();
            assert_eq!(
                lookup.url.path(),
                format!("/admin/realms/{USER_REALM}/users"),
                "{username:?}"
            );
            assert_eq!(
                query,
                [
                    ("username".to_owned(), username.to_owned()),
                    ("exact".to_owned(), "true".to_owned()),
                ],
                "{username:?}"
            );
        }
    }

    /// An empty, `.` or `..` id would be dropped from the path, turning the lookup of one user into a
    /// listing of all of them, and a line break would be stripped, looking up another user.
    #[tokio::test]
    async fn keycloak_rejects_an_id_that_cannot_be_a_path_segment() {
        for user_id in ["", ".", "..", "ad\nmin"] {
            let mock_server = MockServer::start().await;
            mock_token(&mock_server, Some(3600), Some(1)).await;

            let error = get_user_info_by_id(&backend_for(&mock_server), user_id)
                .await
                .expect_err("the id is rejected before Keycloak is asked");

            assert!(
                matches!(error, Error::ConstructUserUrl { .. }),
                "for {user_id:?} got {error}"
            );
            assert_eq!(
                http_error::Error::status_code(&error),
                StatusCode::BAD_REQUEST
            );
            assert!(received_lookups(&mock_server).await.is_empty());
        }
    }

    /// The groups are requested for the id in Keycloak's own answer, so an id that cannot be a path
    /// segment is a fault of the backend and must not be reported as a bad request of the caller.
    #[tokio::test]
    async fn keycloak_reports_an_unusable_id_in_its_own_answer_as_a_backend_fault() {
        let mock_server = MockServer::start().await;
        mock_token(&mock_server, Some(3600), Some(1)).await;
        Mock::given(method("GET"))
            .and(path(format!("/admin/realms/{USER_REALM}/users/{USER_ID}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "",
                "username": "alice",
            })))
            .mount(&mock_server)
            .await;

        let error = get_user_info_by_id(&backend_for(&mock_server), USER_ID)
            .await
            .expect_err("the groups of a user without an id cannot be requested");

        assert!(
            matches!(error, Error::ConstructUserGroupsUrl { .. }),
            "{error}"
        );
        assert_eq!(
            http_error::Error::status_code(&error),
            StatusCode::BAD_GATEWAY
        );
    }

    /// A root path without a trailing slash is kept, so a Keycloak under `/auth` is asked at
    /// `/auth/realms/...`.
    #[tokio::test]
    async fn keycloak_keeps_the_root_path() {
        let mock_server = MockServer::start().await;
        crate::backend::test_mocks::mock_token(
            &mock_server,
            format!("/auth/realms/{ADMIN_REALM}/protocol/openid-connect/token"),
            Some(3600),
            Some(1),
        )
        .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/auth/admin/realms/{USER_REALM}/users/{USER_ID}"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": USER_ID,
                "username": "alice",
            })))
            .expect(1)
            .mount(&mock_server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/auth/admin/realms/{USER_REALM}/users/{USER_ID}/groups"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
            .expect(1)
            .mount(&mock_server)
            .await;

        let mut backend = backend_for(&mock_server);
        backend.config.root_path = "/auth".to_owned();

        get_user_info_by_id(&backend, USER_ID)
            .await
            .expect("Keycloak is reached under its root path");
    }
}
