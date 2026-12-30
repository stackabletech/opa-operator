# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Added

- Add the `config.containerdebug` field to roles and role groups ([#914]).
- Add `status.observedGeneration` to the status of the OpaCluster. It is the
  `metadata.generation` which was last reconciled successfully. If it is lower than the current
  one, then the current spec is not applied ([#926]).
- Add `status.reconciledByOperatorVersion` to the status of the OpaCluster. It is the version of
  the operator which last reconciled the cluster successfully, so it shows whether the cluster
  was reconciled after an operator upgrade ([#926]).

### Changed

- Bump `stackable-operator` to 0.124.0 ([#921]).
- All containers the operator creates now set `allowPrivilegeEscalation: false` and drop all
  capabilities, so product Pods meet the `restricted` Pod Security Standard ([#921]).
- BREAKING: The user-info-fetcher and resource-info-fetcher use rustls (aws-lc-rs) instead of
  OpenSSL for all TLS connections: LDAP (Active Directory, OpenLDAP) and HTTP (Keycloak, Entra,
  XFSC AAS, DataHub) ([#921]).
  Certificate checks are stricter: the server certificate must have a matching Subject Alternative
  Name (the Common Name is not used), and SHA-1 signatures are rejected.
  The server must support TLS 1.3, or TLS 1.2 with an ECDHE cipher suite using AES-GCM or
  ChaCha20-Poly1305.
  For Active Directory, this excludes Windows Server 2012 R2 with RSA certificates.

### Fixed

- Fresh clusters created with `clusterOperation.reconciliationPaused` set to `true` no longer put
  the operator into an endless reconciliation loop ([#921]).
- The OPA and bundle-builder containers now report the exit status of their process. Previously the
  status was discarded and the containers always exited `0`, so a crashed OPA was reported to
  Kubernetes as a clean exit ([#921]).
- An `OpaCluster` with a non-ASCII `spec.image.productVersion` or custom image tag no longer
  crashes the operator. Resolving the product image panicked when it truncated the version label
  at a byte inside a multi-byte character, which put the operator into `CrashLoopBackOff` and
  stopped the reconciliation of every OPA cluster until the object was deleted. The object
  is now rejected with a reconciliation error ([#921]).
- Update the conditions of the OpaCluster if the reconciliation failed. Before, they kept
  showing the state of the last successful reconciliation, e.g. `Available=True` or
  `ReconciliationPaused=True`. The error itself is not part of the status, it is only published
  as an Event ([#926]).

[#914]: https://github.com/stackabletech/opa-operator/pull/914
[#921]: https://github.com/stackabletech/opa-operator/pull/921
[#926]: https://github.com/stackabletech/opa-operator/pull/926

## [26.7.1] - 2026-12-16

### Fixed

- The user-info-fetcher Entra backend now encodes the user id and the username as a single URL path
  segment. An empty, `.` or `..` id or username, or one containing a line break, is rejected with
  `400` ([#923]).
  Backport of [#909].
- The user-info-fetcher Keycloak backend now encodes the user id as a single URL path segment, and
  sends the username as a query parameter instead of appending it to the URL as text, so that a
  username can no longer add or override search parameters. An empty, `.` or `..` id, or one
  containing a line break, is rejected with `400` ([#923]).
  Backport of [#909].
- The user-info-fetcher Keycloak backend no longer drops a configured `rootPath` from the URLs it
  requests, so a Keycloak served below a sub-path, like `/auth`, can now be reached ([#923]).
  Backport of [#909].

[#923]: https://github.com/stackabletech/opa-operator/pull/923

## [26.11.0] - 2026-11-20

## [26.11.0-rc1] - 2026-11-19

### Added

- Support floating tags for product images via the new `spec.image.stackableVersionPolicy` field
  ([#891]).
- Add an initial version of resource-info-fetcher, which is similar to user-info-fetcher,
  but allows to fetch additional metadata about resource information from a data catalog.
  For now only DataHub is supported.
  Also, a rego-rule library has been added to make it easier to call resource-info-fetcher from within OPA.
  The API (especially the response) might change in the future once more data catalogs are supported ([#863]).
- Allow specifying the maximum number of cached entries in the user-info-fetcher, defaulting to `10000`.
  The cache was previously unbounded, which a caller could exploit to exhaust the memory limit of
  the sidecar, as cache keys are built from caller-supplied parameters. Entries beyond the limit are now
  evicted least-recently-used first ([#863]).
- The `servers` role can now run as a `Deployment` instead of a `DaemonSet`, selected via
  `spec.servers.roleConfig.workloadKind` ([#873]).
- A `PodDisruptionBudget` is now written out for the `servers` role when it runs as a `Deployment`,
  with `maxUnavailable: 1`. Configurable via `spec.servers.roleConfig.podDisruptionBudget` ([#873]).
- Add `/ready` endpoint to the operator Deployment, which reports the CRD installation status ([#894]).
- The logs of the `containerdebug` process are now collected by the Vector agent and forwarded to
  the Vector aggregator ([#912]).

### Changed

- OPA Pods now default to a soft anti-affinity that spreads them across nodes. This is a no-op for a
  `DaemonSet`, which already runs one Pod per node, but keeps a `Deployment`'s replicas from being deployed together ([#873]).
  evicted least-recently-used first ([#863]).
- BREAKING: `spec.image.stackableVersion` must now be a full, valid semver version, e.g. `26.7.1`.
  Abbreviated values such as `26.7` are no longer accepted ([#891]).
- BREAKING: `spec.image.pullPolicy` now defaults to `IfNotPresent` for non-floating tags instead of
  always defaulting to `Always` ([#891]).
- Internal operator refactoring: introduce a build() step in the reconciler that
  assembles all relevant Kubernetes resources before anything is applied ([#852]).
- Bump `stackable-operator` to 0.121.0 ([#867], [#880], [#891], [#894], [#904]).
- The RBAC ServiceAccount and RoleBinding are now built with the operator-rs `v2::rbac`
  functions and carry the full set of recommended labels ([#861]).
- All product containers now run with `securityContext.runAsNonRoot` set to `true` to improve security ([#871]).
- The user-info-fetcher Keycloak and Entra backends now cache their OAuth2 access token for the
  lifetime the identity provider reports, instead of minting a new one for every user lookup. This
  removes one round trip per lookup. If the provider rejects the cached token before it expires, it is
  re-minted and the lookup is retried once ([#863]).
- Environment variable overrides (`envOverrides`) are now applied after all environment
  variables set by the operator. In particular, `CONTAINERDEBUG_LOG_DIRECTORY` can now be
  overridden, whereas previously the operator's value always took precedence ([#880]).
- BREAKING: The `userinfo` and `resourceinfo` rego rule libraries now only return a value when the
  fetcher answers `200 OK`, and pass an explicit 5 second timeout. Previously the body of an error
  response was returned to the policy as if it were user/resource information, so a rule defaulting a
  missing field (`object.get(user, "groups", [])` and the like) read a failed lookup as "this user is
  in no groups" and allowed what it should have denied. Such a lookup is now undefined instead. Rules
  must require a positive signal to deny on a failed lookup; where the product's OPA client allows
  it, also set `strict-builtin-errors=true` on the decision query so that a failed lookup fails the
  whole decision ([#880]).
- BREAKING: The volume holding the user-info-fetcher credentials is now called
  `user-info-fetcher-credentials` instead of `credentials`, so that it does not collide with the
  resource-info-fetcher's. A `podOverrides` patching that volume or its volume mount by name must be
  adjusted, otherwise it silently stops applying ([#863]).
- The user-info-fetcher now logs a failed lookup once, where the backend was queried, instead of once
  per response it is rendered into, and logs a request it rejects as the caller's fault (an unknown
  user) at `debug` rather than `warn`. Any caller could previously fill the log with `warn` lines by
  asking about users that do not exist ([#863]).
- BREAKING: Remove the `app.kubernetes.io/component` and `app.kubernetes.io/role-group` labels
  from the resources they don't apply to (previously set to `none` or a placeholder value):
  the role-level Service (`<cluster>-server`) and the discovery ConfigMap lose
  `app.kubernetes.io/role-group`, and the RBAC ServiceAccount and RoleBinding lose both labels (previously `none`). Anything selecting on these label values must be adjusted. All resources can be updated in place; no manual
  deletion is required ([#880]).
- The operator now watches all resources that it creates and early-exits the reconcile action when the
  cluster is marked for deletion ([#882]).
- Make operations infallible where dependent on static inputs ([#886], [#889]).
- Support Vector 0.58.0 ([#899], [#905], [#906]).
- test: Bump opa latest to 1.20.2, removed 1.12.3 ([#901]).
- Update docs to version 1.20.2 ([#903]).
- All pods now set `securityContext.seccompProfile.type` to `RuntimeDefault` ([#904]).
- Replace the unmaintained `serde_yaml` with `yaml_serde` ([#904]).
- The operator Deployment runs with a restricted security context and a read-only root filesystem, so it can be deployed into namespaces that enforce the `restricted` Pod Security Standard ([#908]).

### Fixed

- The file logs of the user-info-fetcher and resource-info-fetcher sidecars are now collected by the
  Vector agent. Both sidecars log below `/stackable/log`, but did not mount the shared `log` volume,
  so their logs were unreachable for Vector and not accounted for in the volume's size limit ([#863]).
- Both info-fetchers now re-read their credential from the mounted Secret when
  the backend rejects it, and retry the request once with the new value ([#863]).
- The user-info-fetcher Keycloak and Entra backends now only report a `404` from
  the identity provider as a missing user ([#863]).
- A failed user lookup is now cached for a few seconds, as a failed resource
  lookup already was ([#863]).
- Fix a longstanding problem of including empty `categories`, `shortNames` and `additionalPrinterColumns` in the CRDs,
  which could cause problems with GitOps tools (e.g. ArgoCD) reporting a diff in the custom resources.
  See [our internal issue](https://github.com/stackabletech/hdfs-operator/issues/626) and [the fix](https://github.com/kube-rs/kube/pull/2042) for details ([#871]).
- The reconciler now applies resources and derives the cluster status in discrete
  apply and update_status steps for the `opa_controller` ([#872]).
- The user-info-fetcher Entra backend now encodes the user id and the username as a single URL path
  segment. An empty, `.` or `..` id or username, or one containing a line break, is rejected with
  `400` ([#909]).
- The user-info-fetcher Keycloak backend now encodes the user id as a single URL path segment, and
  sends the username as a query parameter instead of appending it to the URL as text, so that a
  username can no longer add or override search parameters. An empty, `.` or `..` id, or one
  containing a line break, is rejected with `400` ([#909]).
- The user-info-fetcher Keycloak backend no longer drops a configured `rootPath` from the URLs it
  requests, so a Keycloak served below a sub-path, like `/auth`, can now be reached ([#909]).
- The `containerdebug` process writes its log file again. The operator set
  `CONTAINERDEBUG_LOG_DIRECTORY` on the OPA container, which containerdebug stopped reading in its
  version 0.2.0 when it moved to `stackable-telemetry`; the directory is now set via
  `FILE_LOG_DIRECTORY`, with an hourly rotation that keeps at most two files ([#912]).
- The `tracing-rs` transform of the Vector agent no longer discards log events. A message which is
  not a string is kept among the other fields, a `fields` object which is not an object falls back
  to the raw line, and a missing timestamp is recorded as an error ([#912]).

[#852]: https://github.com/stackabletech/opa-operator/pull/852
[#861]: https://github.com/stackabletech/opa-operator/pull/861
[#863]: https://github.com/stackabletech/opa-operator/pull/863
[#867]: https://github.com/stackabletech/opa-operator/pull/867
[#871]: https://github.com/stackabletech/opa-operator/pull/871
[#872]: https://github.com/stackabletech/opa-operator/pull/872
[#873]: https://github.com/stackabletech/opa-operator/pull/873
[#880]: https://github.com/stackabletech/opa-operator/pull/880
[#882]: https://github.com/stackabletech/opa-operator/pull/882
[#886]: https://github.com/stackabletech/opa-operator/pull/886
[#889]: https://github.com/stackabletech/opa-operator/pull/889
[#891]: https://github.com/stackabletech/opa-operator/pull/891
[#894]: https://github.com/stackabletech/opa-operator/pull/894
[#899]: https://github.com/stackabletech/opa-operator/pull/899
[#901]: https://github.com/stackabletech/opa-operator/pull/901
[#903]: https://github.com/stackabletech/opa-operator/pull/903
[#904]: https://github.com/stackabletech/opa-operator/pull/904
[#905]: https://github.com/stackabletech/opa-operator/pull/905
[#906]: https://github.com/stackabletech/opa-operator/pull/906
[#908]: https://github.com/stackabletech/opa-operator/pull/908
[#909]: https://github.com/stackabletech/opa-operator/pull/909
[#912]: https://github.com/stackabletech/opa-operator/pull/912

## [26.7.0] - 2026-07-21

## [26.7.0-rc1] - 2026-07-16

### Added

- Added support for OPA `1.16.2`. `1.12.3` is now deprecated ([#838]).
- BREAKING: Add required CLI argument and env var to set the image repository used to construct final product image names: `IMAGE_REPOSITORY` (`--image-repository`), eg. `oci.example.org/my/namespace` ([#830]).
- Support `configOverrides` for `config.json` ([#818], [#831]).
- Add a description for the `OpaCluster` CRD, which shows up in the generated CRD ([#843]).

### Changed

- Bump `stackable-operator` to 0.113.3 and `snafu` to 0.9 ([#818], [#830], [#842], [#851]).
- Set `maxSurge=1` and `maxUnavailable=0` on the OPA DaemonSet rolling update strategy to eliminate
  availability gaps during rolling updates ([#819]).
- Document Helm deployed RBAC permissions and remove unnecessary permissions ([#820]).
- Internal operator refactoring: introduce dereference() and validate() steps in the reconciler ([#836]).
- test: Bump vector-aggregator to 0.55.0, replace /graphql call with gRPC call ([#840]).
- BREAKING: Removed product-config machinery. This is a breaking change in terms of configuration.
  Users relying on the product-config `properties.yaml` file have to set these properties via the CRD.
  JsonPatches has been renamed to JsonPatch ([#842]).
- Apply a 60s request and 15s connect timeout to all user-info-fetcher outbound HTTP backends
  (Keycloak, Entra, XFSC AAS), which previously waited indefinitely ([#859]).

### Fixed

- The user-info-fetcher Entra backend now follows Microsoft Graph's `@odata.nextLink` pagination
  links - up to 100 times - to fetch 999 group memberships per result page, resulting in a maximum
  of 99900 fetched memberships for a single user ([#859]).

### Removed

- BREAKING: Removed support for OPA `1.8.0` ([#838]).

[#818]: https://github.com/stackabletech/opa-operator/pull/818
[#819]: https://github.com/stackabletech/opa-operator/pull/819
[#820]: https://github.com/stackabletech/opa-operator/pull/820
[#830]: https://github.com/stackabletech/opa-operator/pull/830
[#831]: https://github.com/stackabletech/opa-operator/pull/831
[#836]: https://github.com/stackabletech/opa-operator/pull/836
[#838]: https://github.com/stackabletech/opa-operator/pull/838
[#840]: https://github.com/stackabletech/opa-operator/pull/840
[#842]: https://github.com/stackabletech/opa-operator/pull/842
[#843]: https://github.com/stackabletech/opa-operator/pull/843
[#851]: https://github.com/stackabletech/opa-operator/pull/851
[#859]: https://github.com/stackabletech/opa-operator/pull/859

## [26.3.0] - 2026-03-16

## [26.3.0-rc1] - 2026-03-16

### Added

- Add support for OPA 1.12.3 ([#797], [#805]).
- Add support for OpenLDAP backend to user-info-fetcher ([#779]).
- Bump testing-tools to `0.3.0-stackable0.0.0-dev` ([#793]).
- Support objectOverrides using `.spec.objectOverrides`.
  See [objectOverrides concepts page](https://docs.stackable.tech/home/nightly/concepts/overrides/#object-overrides) for details ([#795]).
- Support `cliOverrides` to allow customization of OPA command-line arguments at role and rolegroup levels ([#803]).

### Changed

- Bump stackable-operator to 0.108.0 and strum to 0.28 ([#810], [#812]).
- Gracefully shutdown all concurrent tasks by forwarding the SIGTERM signal ([#804]).
- Introduce `v1alpha2` OpaCluster and mark UIF Entra backend as non-experimental ([#801]).
- Deprecate OPA 1.8.0 ([#797]).
- user-info-fetcher: Move backend initialization and credential resolution into backend-specific implementations ([#782]).

### Fixed

- Prevent unnecessary warning messages in the OPA logs caused by setting a service for the Prometheus status ([#799]).
- Fix "404 page not found" error for the initial object list ([#812]).

### Removed

- Remove support for OPA 1.4.2 ([#797]).

[#779]: https://github.com/stackabletech/opa-operator/pull/779
[#782]: https://github.com/stackabletech/opa-operator/pull/782
[#793]: https://github.com/stackabletech/opa-operator/pull/793
[#795]: https://github.com/stackabletech/opa-operator/pull/795
[#797]: https://github.com/stackabletech/opa-operator/pull/797
[#799]: https://github.com/stackabletech/opa-operator/pull/799
[#801]: https://github.com/stackabletech/opa-operator/pull/801
[#803]: https://github.com/stackabletech/opa-operator/pull/803
[#804]: https://github.com/stackabletech/opa-operator/pull/804
[#805]: https://github.com/stackabletech/opa-operator/pull/805
[#810]: https://github.com/stackabletech/opa-operator/pull/810
[#812]: https://github.com/stackabletech/opa-operator/pull/812

## [25.11.0] - 2025-11-07

## [25.11.0-rc1] - 2025-11-06

### Added

- Add end-of-support checker which can be controlled with environment variables and CLI arguments ([#771]).
  - `EOS_CHECK_MODE` (`--eos-check-mode`) to set the EoS check mode. Currently, only "offline" is supported.
  - `EOS_INTERVAL` (`--eos-interval`) to set the interval in which the operator checks if it is EoS.
  - `EOS_DISABLED` (`--eos-disabled`) to disable the EoS checker completely.
- Add a dedicated per-rolegroup `-metrics` Service, which can be used to get Prometheus metrics ([#748]).
- Expose more Prometheus metrics, such as successful or failed bundle loads and information about the OPA environment ([#748]).
- Helm: Allow Pod `priorityClassName` to be configured ([#762]).
- Add support for OPA `1.8.0` ([#765]).
- Add `prometheus.io/path|port|scheme` annotations to metrics service ([#767]).
- Add support for TLS ([#774])

### Changed

- Bump stackable-operator to `0.100.1` ([#772]).
- BREAKING: The per-rolegroup services now only serves the HTTP port and has a `-headless` suffix to better indicate their
  purpose and to be consistent with other operators ([#748]).
- BREAKING: The per-role server service is now prefixed with `-server` to be consistent with other operators ([#748]).
- The User info fetcher is no longer an experimental feature ([#752]).
- Deprecate support for OPA `1.4.2` ([#765]).

### Fixed

- Fixed `envOverrides` not getting applied due to not being added to the product config machinery ([#754]).

### Removed

- Remove support for OPA `1.0.1` ([#765]).

[#748]: https://github.com/stackabletech/opa-operator/pull/748
[#752]: https://github.com/stackabletech/opa-operator/pull/752
[#754]: https://github.com/stackabletech/opa-operator/pull/754
[#762]: https://github.com/stackabletech/opa-operator/pull/762
[#765]: https://github.com/stackabletech/opa-operator/pull/765
[#767]: https://github.com/stackabletech/opa-operator/pull/767
[#771]: https://github.com/stackabletech/opa-operator/pull/771
[#772]: https://github.com/stackabletech/opa-operator/pull/772
[#774]: https://github.com/stackabletech/opa-operator/pull/774

## [25.7.0] - 2025-07-23

## [25.7.0-rc1] - 2025-07-18

### Added

- Adds new telemetry CLI arguments and environment variables ([#715], [#744]).
  - Use `--file-log-max-files` (or `FILE_LOG_MAX_FILES`) to limit the number of log files kept.
  - Use `--file-log-rotation-period` (or `FILE_LOG_ROTATION_PERIOD`) to configure the frequency of rotation.
  - Use `--console-log-format` (or `CONSOLE_LOG_FORMAT`) to set the format to `plain` (default) or `json`.
- Log the startup event for bundle-builder and user-info-fetcher ([#703]).
- Support experimental user-info-fetcher Entra backend to fetch user groups ([#712]).
- Add support for OPA `1.4.2` ([#723]).
- Add RBAC rule to helm template for automatic cluster domain detection ([#743]).

### Changed

- BREAKING: Replace stackable-operator `initialize_logging` with stackable-telemetry `Tracing` ([#703], [#710], [#715], [#744]).
  - operator-binary:
    - The console log level was set by `OPA_OPERATOR_LOG`, and is now set by `CONSOLE_LOG_LEVEL`.
    - The file log level was set by `OPA_OPERATOR_LOG`, and is now set by `FILE_LOG_LEVEL`.
    - The file log directory was set by `OPA_OPERATOR_LOG_DIRECTORY`, and is now set
      by `FILE_LOG_DIRECTORY` (or via `--file-log-directory <DIRECTORY>`).
  - bundle-builder:
    - The console log level was set by `OPA_BUNDLE_BUILDER_LOG`, and is now set by `CONSOLE_LOG_LEVEL`.
    - The file log level was set by `OPA_BUNDLE_BUILDER_LOG`, and is now set by `FILE_LOG_LEVEL`.
    - The file log directory was set by `OPA_BUNDLE_BUILDER_LOG_DIRECTORY`, and is now set
      by `FILE_LOG_DIRECTORY` (or via `--file-log-directory <DIRECTORY>`).
  - user-info-fetcher:
    - The console log level was set by `OPA_OPERATOR_LOG`, and is now set by `CONSOLE_LOG_LEVEL`.
    - The file log level was set by `OPA_OPERATOR_LOG`, and is now set by `FILE_LOG_LEVEL`.
    - The file log directory was set by `OPA_OPERATOR_LOG_DIRECTORY`, and is now set
      by `FILE_LOG_DIRECTORY` (or via `--file-log-directory <DIRECTORY>`).
  - Replace stackable-operator `print_startup_string` with `tracing::info!` with fields.
- BREAKING: Inject the vector aggregator address into the vector config using the env var `VECTOR_AGGREGATOR_ADDRESS` instead
    of having the operator write it to the vector config ([#707]).
- test: Bump to Vector 0.46.1 ([#721]).
- Use versioned common structs ([#727]).
- BREAKING: Previously this operator would hardcode the UID and GID of the Pods being created to 1000/0, this has changed now ([#732])
  - The `runAsUser` and `runAsGroup` fields will not be set anymore by the operator
  - The defaults from the docker images itself will now apply, which will be different from 1000/0 going forward
  - This is marked as breaking because tools and policies might exist, which require these fields to be set
- user-info-fetcher: the AD backend now uses the Kerberos realm to expand the user search filter ([#737])
- BREAKING: Bump stackable-operator to 0.94.0 and update other dependencies ([#743], [#744]).
  - The default Kubernetes cluster domain name is now fetched from the kubelet API unless explicitly configured.
  - This requires operators to have the RBAC permission to get nodes/proxy in the apiGroup "". The helm-chart takes care of this.
  - The CLI argument `--kubernetes-node-name` or env variable `KUBERNETES_NODE_NAME` needs to be set. The helm-chart takes care of this.
- The operator helm-chart now grants RBAC `patch` permissions on `events.k8s.io/events`,
  so events can be aggregated (e.g. "error happened 10 times over the last 5 minutes") ([#745]).

### Fixed

- Use `json` file extension for log files ([#709]).
- Allow uppercase characters in domain names ([#743]).
- Add missing RBAC permission to patch Kubernetes `events` used for error reporting to helm-chart ([#744]).
- Correctly propagate the Kubernetes cluster domain to the `opa-bundle-builder` and `user-info-fetcher` sidecars ([#744]).

### Removed

- Remove support for OPA `0.67.1` ([#723]).
- Remove the `lastUpdateTime` field from the stacklet status ([#743]).
- Remove role binding to legacy service accounts ([#743]).

[#703]: https://github.com/stackabletech/opa-operator/pull/703
[#707]: https://github.com/stackabletech/opa-operator/pull/707
[#709]: https://github.com/stackabletech/opa-operator/pull/709
[#710]: https://github.com/stackabletech/opa-operator/pull/710
[#712]: https://github.com/stackabletech/opa-operator/pull/712
[#715]: https://github.com/stackabletech/opa-operator/pull/715
[#721]: https://github.com/stackabletech/opa-operator/pull/721
[#723]: https://github.com/stackabletech/opa-operator/pull/723
[#727]: https://github.com/stackabletech/opa-operator/pull/727
[#732]: https://github.com/stackabletech/opa-operator/pull/732
[#737]: https://github.com/stackabletech/opa-operator/pull/737
[#743]: https://github.com/stackabletech/opa-operator/pull/743
[#744]: https://github.com/stackabletech/opa-operator/pull/744
[#745]: https://github.com/stackabletech/opa-operator/pull/745

## [25.3.0] - 2025-03-21

### Added

- Run a `containerdebug` process in the background of each OPA container to collect debugging information ([#666]).
- Added support for OPA `1.0.x` ([#677]) and ([#687]).
- Aggregate emitted Kubernetes events on the CustomResources ([#675]).
- Added support for filtering groups searched by Active Directory ([#693]).

### Removed

- Removed support for OPA `0.66.0` ([#677]).

### Changed

- Bump `stackable-operator` to 0.87.0 and `stackable-versioned` to 0.6.0 ([#696]).
- Default to OCI for image metadata and product image selection ([#671]).
- Active Directory backend for user-info-fetcher now uses the `service={opacluster}` scope rather than `pod,node` ([#698]).

[#666]: https://github.com/stackabletech/opa-operator/pull/666
[#671]: https://github.com/stackabletech/opa-operator/pull/671
[#675]: https://github.com/stackabletech/opa-operator/pull/675
[#677]: https://github.com/stackabletech/opa-operator/pull/677
[#687]: https://github.com/stackabletech/opa-operator/pull/687
[#693]: https://github.com/stackabletech/opa-operator/pull/693
[#696]: https://github.com/stackabletech/opa-operator/pull/696
[#698]: https://github.com/stackabletech/opa-operator/pull/698

## [24.11.1] - 2025-01-10

### Fixed

- BREAKING: Use distinct ServiceAccounts for the Stacklets, so that multiple Stacklets can be
  deployed in one namespace. Existing Stacklets will use the newly created ServiceAccounts after
  restart ([#656]).

[#656]: https://github.com/stackabletech/opa-operator/pull/656

## [24.11.0] - 2024-11-18

### Added

- Added regorule library for accessing user-info-fetcher ([#580]).
- Added support for OPA 0.67.1 ([#616]).
- The operator can now run on Kubernetes clusters using a non-default cluster domain.
  Use the env var `KUBERNETES_CLUSTER_DOMAIN` or the operator Helm chart property `kubernetesClusterDomain` to set a non-default cluster domain ([#637]).
- Added Active Directory backend for user-info-fetcher ([#622]).

### Changed

- Rewrite of the OPA bundle builder ([#578]).
- Reduce CRD size from `468KB` to `42KB` by accepting arbitrary YAML input instead of the underlying schema for the following fields ([#621]):
  - `podOverrides`
  - `affinity`

### Fixed

- Bundle builder should no longer keep serving deleted rules until it is restarted ([#578]).
- Failing to parse one `OpaCluster` should no longer cause the whole operator to stop functioning ([#638]).

### Removed

- Remove support for OPA 0.61.0 ([#616]).

[#578]: https://github.com/stackabletech/opa-operator/pull/578
[#580]: https://github.com/stackabletech/opa-operator/pull/580
[#616]: https://github.com/stackabletech/opa-operator/pull/616
[#621]: https://github.com/stackabletech/opa-operator/pull/621
[#622]: https://github.com/stackabletech/opa-operator/pull/622
[#637]: https://github.com/stackabletech/opa-operator/pull/637
[#638]: https://github.com/stackabletech/opa-operator/pull/638

## [24.7.0] - 2024-07-24

### Added

- Support enabling decision logs ([#555]).

### Changed

- Bump `stackable-operator` to `0.70.0`, `product-config` to `0.7.0`, and other dependencies  ([#595]).

### Fixed

- Processing of corrupted log events fixed; If errors occur, the error
  messages are added to the log event ([#583]).

## Removed

- Dead code ([#596]).

[#555]: https://github.com/stackabletech/opa-operator/pull/555
[#583]: https://github.com/stackabletech/opa-operator/pull/583
[#595]: https://github.com/stackabletech/opa-operator/pull/595
[#596]: https://github.com/stackabletech/opa-operator/pull/596

## [24.3.0] - 2024-03-20

### Added

- Add user-info-fetcher to fetch user metadata from directory services ([#433]).
- Helm: support labels in values.yaml ([#507]).
- Added support for OPA 0.61.0 ([#518]).

### Changed

- [BREAKING]: Remove legacy `nodeSelector` on rolegroups. Use the field `affinity.nodeAffinity` instead ([#433]).

### Removed

- Removed support for OPA 0.51.0 ([#518]).

[#433]: https://github.com/stackabletech/opa-operator/pull/433
[#507]: https://github.com/stackabletech/opa-operator/pull/507
[#518]: https://github.com/stackabletech/opa-operator/pull/518

## [23.11.0] - 2023-11-24

### Added

- Default stackableVersion to operator version ([#467]).
- Document we don't create PodDisruptionBudgets ([#480]).
- Added support for 0.57.0 ([#482]).
- Support graceful shutdown ([#487]).
- Disable OPA telemetry ([#487]).

### Changed

- `vector` `0.26.0` -> `0.33.0` ([#465], [#482]).
- `operator-rs` `0.44.0` -> `0.55.0` ([#467], [#480], [#482]).

### Removed

- Removed support for versions 0.45.0, 0.41.0, 0.37.2, 0.28.0, 0.27.1 ([#482]).

[#465]: https://github.com/stackabletech/opa-operator/pull/465
[#467]: https://github.com/stackabletech/opa-operator/pull/467
[#480]: https://github.com/stackabletech/opa-operator/pull/480
[#482]: https://github.com/stackabletech/opa-operator/pull/482
[#487]: https://github.com/stackabletech/opa-operator/pull/487

## [23.7.0] - 2023-07-14

### Added

- Generate OLM bundle for Release 23.4.0 ([#442]).
- Missing CRD defaults for `status.conditions` field ([#443]).
- Support for OPA 0.51.0 ([#451]).
- Set explicit resources on all containers ([#453]).
- Support `podOverrides` ([#458]).

### Changed

- operator-rs: `0.40.1` -> `0.44.0` ([#440], [#460]).
- Use 0.0.0-dev product images for testing ([#441]).
- Use testing-tools 0.2.0 ([#441]).
- Added kuttl test suites ([#455]).
- Set explicit resources on all containers ([#453], [#456]).

### Fixed

- Migrate "opa-bundle-builder" container name from <= 23.1 releases ([#445]).
- Increase the size limit of the log volume ([#460]).

[#440]: https://github.com/stackabletech/opa-operator/pull/440
[#441]: https://github.com/stackabletech/opa-operator/pull/441
[#442]: https://github.com/stackabletech/opa-operator/pull/442
[#443]: https://github.com/stackabletech/opa-operator/pull/443
[#445]: https://github.com/stackabletech/opa-operator/pull/445
[#451]: https://github.com/stackabletech/opa-operator/pull/451
[#453]: https://github.com/stackabletech/opa-operator/pull/453
[#455]: https://github.com/stackabletech/opa-operator/pull/455
[#456]: https://github.com/stackabletech/opa-operator/pull/456
[#458]: https://github.com/stackabletech/opa-operator/pull/458
[#460]: https://github.com/stackabletech/opa-operator/pull/460

## [23.4.0] - 2023-04-17

### Added

- Cluster status conditions ([#428]).
- Extend cluster resources for status and cluster operation (paused, stopped) ([430]).

### Changed

- [BREAKING] Support specifying Service type.
  This enables us to later switch non-breaking to using `ListenerClasses` for the exposure of Services.
  This change is breaking, because - for security reasons - we default to the `cluster-internal` `ListenerClass`.
  If you need your cluster to be accessible from outside of Kubernetes you need to set `clusterConfig.listenerClass`
  to `external-unstable` or `external-stable` ([#432]).
- `operator-rs` `0.27.1` -> `0.40.1` ([#411], [#420], [#430], [#431]).
- Fragmented `OpaConfig` ([#411]).
- Bumped stackable image versions to `23.4.0-rc2` ([#420]).
- Enabled logging ([#420]).
- Openshift compatibility: extended roles ([#431]).
- Use operator-rs `build_rbac_resources` method ([#431]).

[#411]: https://github.com/stackabletech/opa-operator/pull/411
[#420]: https://github.com/stackabletech/opa-operator/pull/420
[#428]: https://github.com/stackabletech/opa-operator/pull/428
[#430]: https://github.com/stackabletech/opa-operator/pull/430
[#431]: https://github.com/stackabletech/opa-operator/pull/431
[#432]: https://github.com/stackabletech/opa-operator/pull/432

## [23.1.0] - 2023-01-23

### Changed

- Updated stackable image versions ([#374]).
- `operator-rs` `0.22.0` -> `0.27.1` ([#377]).
- Don't run init container as root and avoid chmod and chowning ([#382]).
- [BREAKING] Use Product image selection instead of version. `spec.version` has been replaced by `spec.image` ([#385]).
- Support offline mode ([#391]).
- Updated to new docker tags containing the opa-bundle builder ([#391]).

[#374]: https://github.com/stackabletech/opa-operator/pull/374
[#377]: https://github.com/stackabletech/opa-operator/pull/377
[#382]: https://github.com/stackabletech/opa-operator/pull/382
[#385]: https://github.com/stackabletech/opa-operator/pull/385
[#391]: https://github.com/stackabletech/opa-operator/pull/391

## [0.11.0] - 2022-11-07

### Added

- CPU and memory limits are now configurable ([#347]).
- Better documentation on the bundle builder ([#350])
- Support OPA 0.45.0 ([#360]).

[#347]: https://github.com/stackabletech/opa-operator/pull/347
[#350]: https://github.com/stackabletech/opa-operator/pull/350
[#360]: https://github.com/stackabletech/opa-operator/pull/360

## [0.10.0] - 2022-09-06

### Changed

- Include chart name when installing with a custom release name ([#313], [#314]).
- `operator-rs` `0.15.0` -> `0.22.0` ([#315]).

[#313]: https://github.com/stackabletech/opa-operator/pull/313
[#314]: https://github.com/stackabletech/opa-operator/pull/314
[#315]: https://github.com/stackabletech/opa-operator/pull/315

## [0.9.0] - 2022-06-30

### Added

- Reconciliation errors are now reported as Kubernetes events ([#241]).
- Bundle builder side car container that generates bundles from
    `ConfigMap` objects ([#244])
- The command line argument `--opa-builder-clusterrole` for the `run`
    subcommand or the environment variable `OPA_BUNDLE_BUILDER_CLUSTERROLE` to set up
    a service account for the OPA pods ([#244], [#252]).
- The command line argument `--watch-namespace` for the `run` subcommand or
  the environment variable `WATCH_NAMESPACE` can be used to instruct the
  operator to watch a particular namespace. ([#244])
- Added `kuttl` tests from `integration-test` repository ([#289])

### Changed

- `operator-rs` `0.10.0` -> `0.15.0` ([#241], [#244], [#273]).
- BREAKING: Renamed custom resource from `OpenPolicyAgent` to `OpaCluster` ([#244]).
- Replace the `tempdir` crate with `tempfile` ([#287]).
- [BREAKING] Specifying the product version has been changed to adhere to [ADR018](https://docs.stackable.tech/home/contributor/adr/ADR018-product_image_versioning.html) instead of just specifying the product version you will now have to add the Stackable image version as well, so `version: 3.5.8` becomes (for example) `version: 3.5.8-stackable0.1.0` ([#293])

### Removed

- `regoRuleReference` from OpaConfig and CRD respectively ([#273]).

[#241]: https://github.com/stackabletech/opa-operator/pull/241
[#244]: https://github.com/stackabletech/opa-operator/pull/244
[#252]: https://github.com/stackabletech/opa-operator/pull/252
[#273]: https://github.com/stackabletech/opa-operator/pull/273
[#287]: https://github.com/stackabletech/opa-operator/pull/287
[#289]: https://github.com/stackabletech/opa-operator/pull/289
[#293]: https://github.com/stackabletech/opa-operator/pull/293

## [0.8.0] - 2022-02-14

### Added

- monitoring scraping label `prometheus.io/scrape: true` ([#218]).
- supported versions ([#218]).

### Changed

- `operator-rs` `0.8.0` → `0.10.0` ([#202]), ([#218]).
- fixed outdated docs ([#218]).

[#202]: https://github.com/stackabletech/opa-operator/pull/202
[#218]: https://github.com/stackabletech/opa-operator/pull/218

## [0.7.0] - 2022-01-27

### Changed

- BREAKING: STFU rework ([#146]).
- BREAKING: regoRuleReference in config now optional ([#188]).
- Version now a String instead of enum ([#156]).
- `operator-rs` `0.6.0` → `0.8.0` ([#177]).
- Custom resource example now points to regorule-operator service ([#177]).
- `snafu` `0.6.0` → `0.7.0` ([#188]).

### Removed

- Configurable Port from code and product config ([#188]).

[#146]: https://github.com/stackabletech/opa-operator/pull/146
[#156]: https://github.com/stackabletech/opa-operator/pull/156
[#177]: https://github.com/stackabletech/opa-operator/pull/177
[#188]: https://github.com/stackabletech/opa-operator/pull/188

## [0.6.0] - 2021-12-06

## [0.5.0] - 2021-11-12

### Changed

- `operator-rs` `0.3.0` → `0.4.0` ([#119]).
- Adapted pod image and container command to docker image ([#119]).
- BREAKING CRD: Fixed typos `Reporule` to `Regorule` ([#119]).
- Adapted documentation to represent new workflow with docker images ([#119]).

### Removed

- BREAKING monitoring: container port `metrics` temporarily removed (cannot assign the same port to `client` and `metrics`). This will not work with the current monitoring approach ([#119]).

[#119]: https://github.com/stackabletech/opa-operator/pull/119

## [0.4.1] - 2021-10-27

### Added

- Added PartialEq trait to `OpaReference` ([#103]).

### Changed

- `operator-rs`: `0.3.0` ([#115]).
- Renamed crd/util to crd::discovery and added deprecated reexport for backwards compatibility ([#103]).

### Fixed

- Moved `wait_until_crds_present` to operator-binary (preparation for commands) ([#115]).

[#115]: https://github.com/stackabletech/opa-operator/pull/115
[#103]: https://github.com/stackabletech/opa-operator/pull/103

## [0.4.0] - 2021-09-21

### Changed

- `kube-rs`: `0.58` → `0.60` ([#88]).
- `k8s-openapi` `0.12` → `0.13` and features: `v1_21` → `v1_22` ([#88]).
- `operator-rs` `0.2.1` → `0.2.2` ([#88]).

### Removed

- `kube-runtime` dependency ([#88]).

[#88]: https://github.com/stackabletech/opa-operator/pull/88

## [0.3.0] - 2021-09-20

### Added

- Added versioning code from operator-rs for up and downgrades ([#86]).
- Added `ProductVersion` to status ([#86]).
- Added `Condition` to status ([#86]).

[#86]: https://github.com/stackabletech/opa-operator/pull/86

## [0.2.0] - 2021-09-14

### Changed

- **Breaking:** Repository structure was changed and the -server crate renamed to -binary. As part of this change the -server suffix was removed from both the package name for os packages and the name of the executable ([#72]).

## [0.1.0] - 2021.09.07

### Added

- Initial release
