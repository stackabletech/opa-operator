use std::sync::Arc;

use ldap3::LdapConnSettings;
use rustls::{ClientConfig, RootCertStore};
use rustls_pki_types::{CertificateDer, pem::PemObject};
use snafu::{ResultExt, Snafu, ensure};
use stackable_operator::commons::tls_verification::TlsClientDetails;

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("failed to read CA certificates from {path:?}"))]
    ReadCaBundle {
        source: std::io::Error,
        path: String,
    },

    #[snafu(display("failed to parse CA certificates from {path:?}"))]
    ParseCaBundle {
        source: rustls_pki_types::pem::Error,
        path: String,
    },

    #[snafu(display("unable to find any CA certificate in {path:?}"))]
    CaBundleEmpty { path: String },

    #[snafu(display("failed to add CA certificate to the trust store"))]
    AddCaCert { source: rustls::Error },

    #[snafu(display("failed to configure rustls"))]
    ConfigureRustls { source: rustls::Error },
}

/// Configures the [`LdapConnSettings`] according to the specified TLS configuration.
///
/// Without TLS verification, ldap3 accepts any server certificate. With the WebPki CA, ldap3 uses
/// its default configuration, which trusts the system trust store. Only a CA bundle from a
/// SecretClass needs a custom rustls configuration.
//
// NOTE: Must behave like ldap_conn_settings in the user-info-fetcher (backend/ldap_tls.rs): each
// TlsClientDetails case (no verification, SecretClass CA bundle, WebPki) has to map to the same
// trust behaviour, so that a CRD setting means the same for LDAP and HTTP backends.
pub async fn ldap_conn_settings(tls: &TlsClientDetails) -> Result<LdapConnSettings, Error> {
    let settings = LdapConnSettings::new();
    if tls.uses_tls() && !tls.uses_tls_verification() {
        return Ok(settings.set_no_tls_verify(true));
    }
    let Some(ca_bundle_path) = tls.tls_ca_cert_mount_path() else {
        return Ok(settings);
    };

    let ca_bundle = tokio::fs::read(&ca_bundle_path)
        .await
        .context(ReadCaBundleSnafu {
            path: &ca_bundle_path,
        })?;
    let ca_certs = CertificateDer::pem_slice_iter(&ca_bundle)
        .collect::<Result<Vec<_>, _>>()
        .context(ParseCaBundleSnafu {
            path: &ca_bundle_path,
        })?;
    ensure!(
        !ca_certs.is_empty(),
        CaBundleEmptySnafu {
            path: ca_bundle_path
        }
    );
    let mut ca_roots = RootCertStore::empty();
    for ca_cert in ca_certs {
        ca_roots.add(ca_cert).context(AddCaCertSnafu)?;
    }

    // Set the provider explicitly, so that this doesn't depend on which rustls crypto provider
    // features get enabled across the dependency tree.
    let config = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .context(ConfigureRustlsSnafu)?
    .with_root_certificates(ca_roots)
    .with_no_client_auth();
    Ok(settings.set_config(Arc::new(config)))
}
