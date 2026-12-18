//! The update_status step in the OpaCluster controller.

use snafu::{ResultExt, Snafu};
use stackable_opa_operator::crd::{OPA_OPERATOR_NAME, OpaClusterStatus, v1alpha2};
use stackable_operator::{
    client::Client,
    k8s_openapi::api::apps::v1::{DaemonSet, Deployment},
    kube::core::DeserializeGuard,
    status::condition::{
        ConditionBuilder, compute_conditions, daemonset::DaemonSetConditionBuilder,
        deployment::DeploymentConditionBuilder, operations::ClusterOperationsConditionBuilder,
    },
    v2::cluster_status,
};
use strum::{EnumDiscriminants, IntoStaticStr};

use crate::{
    built_info,
    controller::{Applied, KubernetesResources},
    opa_controller::{CONTROLLER_NAME, OPERATOR_NAME, PRODUCT_NAME},
};

#[derive(Snafu, Debug, EnumDiscriminants)]
#[strum_discriminants(derive(IntoStaticStr))]
pub enum Error {
    #[snafu(display("failed to update status"))]
    ApplyStatus {
        source: stackable_operator::client::Error,
    },
}

type Result<T, E = Error> = std::result::Result<T, E>;

/// Patches the conditions in the status of the [`v1alpha2::OpaCluster`] after a reconciliation
/// failed.
///
/// All other status fields are not part of the patch and keep their values. There are no applied
/// resources, so the deployed DaemonSets and Deployments are listed instead. If neither can be
/// listed or none are deployed, the `Available` condition keeps its value.
///
/// `observedGeneration` is not changed, so that a value lower than `metadata.generation` shows
/// that the current spec is not applied.
///
/// The error is not part of the status. The controller publishes it as a Kubernetes Event.
///
/// `opa` may be invalid, i.e. it could not be deserialized. The status is updated in this case
/// as well.
pub async fn update_status_after_error(
    client: &Client,
    opa: &DeserializeGuard<v1alpha2::OpaCluster>,
) {
    // Workloads which could not be listed are treated like workloads which are not deployed.
    let daemon_sets = cluster_status::list_deployed_workloads::<DaemonSet>(
        client,
        &PRODUCT_NAME,
        &OPERATOR_NAME,
        &CONTROLLER_NAME,
        opa,
    )
    .await
    .unwrap_or_default();
    let deployments = cluster_status::list_deployed_workloads::<Deployment>(
        client,
        &PRODUCT_NAME,
        &OPERATOR_NAME,
        &CONTROLLER_NAME,
        opa,
    )
    .await
    .unwrap_or_default();

    let mut ds_cond_builder = DaemonSetConditionBuilder::default();
    for daemon_set in &daemon_sets {
        ds_cond_builder.add(daemon_set.clone());
    }

    let mut deployment_cond_builder = DeploymentConditionBuilder::default();
    for deployment in &deployments {
        deployment_cond_builder.add(deployment.clone());
    }

    // The workload kind is configured per role, so usually only one of the two workload lists is
    // filled. Both are filled if the reconciliation failed while the workload kind was switched.
    // Only builders with resources to judge are passed on.
    let mut workload_condition_builders: Vec<&(dyn ConditionBuilder + Sync)> = Vec::new();
    if !daemon_sets.is_empty() {
        workload_condition_builders.push(&ds_cond_builder);
    }
    if !deployments.is_empty() {
        workload_condition_builders.push(&deployment_cond_builder);
    }

    cluster_status::update_status_after_error(
        client,
        &opa.0,
        |opa| &opa.spec.cluster_operation,
        &workload_condition_builders,
    )
    .await;
}

/// Computes the cluster status from the applied resources and patches it onto the
/// [`v1alpha2::OpaCluster`]. Takes [`KubernetesResources<Applied>`] so the type system proves the
/// status derives from applied resources, not merely built ones.
///
/// The status is only patched if it changed, so that the operator does not trigger its own watch.
pub async fn update_status(
    client: &Client,
    opa: &v1alpha2::OpaCluster,
    applied: &KubernetesResources<Applied>,
) -> Result<()> {
    let status = build_status(opa, &applied.daemon_sets, &applied.deployments);

    if opa.status.as_ref() != Some(&status) {
        client
            .apply_patch_status(OPA_OPERATOR_NAME, opa, &status)
            .await
            .context(ApplyStatusSnafu)?;
    }

    Ok(())
}

fn build_status(
    opa: &v1alpha2::OpaCluster,
    daemon_sets: &[DaemonSet],
    deployments: &[Deployment],
) -> OpaClusterStatus {
    let mut ds_cond_builder = DaemonSetConditionBuilder::default();
    for daemon_set in daemon_sets {
        ds_cond_builder.add(daemon_set.clone());
    }

    let mut deployment_cond_builder = DeploymentConditionBuilder::default();
    for deployment in deployments {
        deployment_cond_builder.add(deployment.clone());
    }

    let cluster_operation_cond_builder =
        ClusterOperationsConditionBuilder::new(&opa.spec.cluster_operation);

    // The workload kind is configured per role, so only one of the two workload lists is filled.
    // Only builders with resources to judge are passed on.
    let mut condition_builders: Vec<&dyn ConditionBuilder> = Vec::new();
    if !daemon_sets.is_empty() {
        condition_builders.push(&ds_cond_builder);
    }
    if !deployments.is_empty() {
        condition_builders.push(&deployment_cond_builder);
    }
    condition_builders.push(&cluster_operation_cond_builder);

    // A paused reconciliation succeeds without applying the spec, so the operator version which
    // applied it keeps its value.
    let reconciled_by_operator_version = if opa.spec.cluster_operation.reconciliation_paused {
        opa.status
            .as_ref()
            .and_then(|status| status.reconciled_by_operator_version.clone())
    } else {
        Some(built_info::PKG_VERSION.to_owned())
    };

    OpaClusterStatus {
        conditions: compute_conditions(opa, &condition_builders),
        observed_generation: opa.metadata.generation,
        reconciled_by_operator_version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cluster at the given generation, as it is before its first reconciliation.
    fn opa(generation: i64) -> v1alpha2::OpaCluster {
        let mut opa: v1alpha2::OpaCluster = serde_json::from_value(serde_json::json!({
            "apiVersion": "opa.stackable.tech/v1alpha2",
            "kind": "OpaCluster",
            "metadata": {
                "name": "opa"
            },
            "spec": {
                "image": { "productVersion": "1.2.3" },
                "servers": {
                    "roleGroups": {
                        "default": {}
                    }
                }
            }
        }))
        .expect("the test cluster should be valid");
        opa.metadata.generation = Some(generation);
        opa
    }

    #[test]
    fn successful_reconciliation_sets_the_observed_generation_and_the_operator_version() {
        let status = build_status(&opa(2), &[DaemonSet::default()], &[]);

        assert_eq!(Some(2), status.observed_generation);
        assert_eq!(
            Some(built_info::PKG_VERSION),
            status.reconciled_by_operator_version.as_deref()
        );
    }

    #[test]
    fn paused_reconciliation_keeps_the_operator_version() {
        let mut opa = opa(1);
        opa.status = Some(OpaClusterStatus {
            reconciled_by_operator_version: Some("previous-version".to_owned()),
            ..OpaClusterStatus::default()
        });
        opa.metadata.generation = Some(2);
        opa.spec.cluster_operation.reconciliation_paused = true;

        let status = build_status(&opa, &[DaemonSet::default()], &[]);

        assert_eq!(Some(2), status.observed_generation);
        assert_eq!(
            Some("previous-version"),
            status.reconciled_by_operator_version.as_deref()
        );
    }

    #[test]
    fn status_is_unchanged_if_nothing_changed() {
        let mut opa = opa(1);
        opa.status = Some(build_status(&opa, &[DaemonSet::default()], &[]));

        let status = build_status(&opa, &[DaemonSet::default()], &[]);

        assert_eq!(opa.status, Some(status));
    }
}
