use rustydream_server::client_lifecycle::*;

#[test]
fn login_is_gated_until_world_startup_and_client_creation() {
    let mut lifecycle = ClientLifecycle::default();
    assert!(
        lifecycle
            .connect(ConnectionId(1), "alice")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        lifecycle.session(ConnectionId(1)).unwrap().state,
        LoginState::WaitingForWorld
    );

    let effects = lifecycle.world_ready().unwrap();
    assert_eq!(
        effects,
        vec![ClientLifecycleEffect::CreateClient {
            connection: ConnectionId(1),
            ckey: "alice".into()
        }]
    );
    assert!(matches!(
        lifecycle.begin_login(ConnectionId(1)),
        Err(ClientLifecycleError::InvalidState { .. })
    ));

    lifecycle
        .client_created(ConnectionId(1), RuntimeEntityId(10))
        .unwrap();
    assert_eq!(
        lifecycle.begin_login(ConnectionId(1)).unwrap(),
        ClientLifecycleEffect::InvokeLogin {
            connection: ConnectionId(1),
            client: RuntimeEntityId(10)
        }
    );
    lifecycle.finish_login(ConnectionId(1), true).unwrap();
    assert_eq!(
        lifecycle.session(ConnectionId(1)).unwrap().state,
        LoginState::LoggedIn
    );
}

#[test]
fn allocated_client_is_visible_during_construction_but_login_stays_gated() {
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    lifecycle.connect(ConnectionId(1), "alice").unwrap();
    lifecycle
        .client_allocated(ConnectionId(1), RuntimeEntityId(10))
        .unwrap();
    let session = lifecycle.session(ConnectionId(1)).unwrap();
    assert_eq!(session.client, Some(RuntimeEntityId(10)));
    assert_eq!(session.state, LoginState::CreatingClient);
    assert!(matches!(
        lifecycle.begin_login(ConnectionId(1)),
        Err(ClientLifecycleError::InvalidState { .. })
    ));
    lifecycle
        .client_created(ConnectionId(1), RuntimeEntityId(10))
        .unwrap();
    assert_eq!(
        lifecycle.session(ConnectionId(1)).unwrap().state,
        LoginState::Ready
    );
}

#[test]
fn disconnect_during_client_construction_deletes_without_logout() {
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    lifecycle.connect(ConnectionId(1), "alice").unwrap();
    lifecycle
        .client_allocated(ConnectionId(1), RuntimeEntityId(10))
        .unwrap();
    assert_eq!(
        lifecycle.disconnect(ConnectionId(1)).unwrap(),
        vec![ClientLifecycleEffect::DeleteClient {
            client: RuntimeEntityId(10)
        }]
    );
}

#[test]
fn mob_association_is_exclusive_and_failed_change_is_transactional() {
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    for id in [1, 2] {
        lifecycle
            .connect(ConnectionId(id), format!("user{id}"))
            .unwrap();
        lifecycle
            .client_created(ConnectionId(id), RuntimeEntityId(id + 10))
            .unwrap();
    }
    lifecycle
        .associate_mob(ConnectionId(1), Some(RuntimeEntityId(50)))
        .unwrap();
    let error = lifecycle
        .associate_mob(ConnectionId(2), Some(RuntimeEntityId(50)))
        .unwrap_err();
    assert_eq!(
        error,
        ClientLifecycleError::MobAlreadyAssigned(RuntimeEntityId(50))
    );
    assert_eq!(
        lifecycle.session(ConnectionId(1)).unwrap().mob,
        Some(RuntimeEntityId(50))
    );
    assert_eq!(lifecycle.session(ConnectionId(2)).unwrap().mob, None);
}

#[test]
fn disconnect_orders_logout_before_client_deletion() {
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    lifecycle.connect(ConnectionId(1), "alice").unwrap();
    lifecycle
        .client_created(ConnectionId(1), RuntimeEntityId(10))
        .unwrap();
    lifecycle
        .associate_mob(ConnectionId(1), Some(RuntimeEntityId(20)))
        .unwrap();
    assert_eq!(
        lifecycle.disconnect(ConnectionId(1)).unwrap(),
        vec![
            ClientLifecycleEffect::InvokeLogout {
                connection: ConnectionId(1),
                client: RuntimeEntityId(10),
                mob: Some(RuntimeEntityId(20))
            },
            ClientLifecycleEffect::DeleteClient {
                client: RuntimeEntityId(10)
            },
        ]
    );
    assert!(lifecycle.session(ConnectionId(1)).is_none());
}

#[test]
fn shutdown_rejects_new_connections_and_drains_sessions_in_order() {
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    for id in [2, 1] {
        lifecycle
            .connect(ConnectionId(id), format!("user{id}"))
            .unwrap();
        lifecycle
            .client_created(ConnectionId(id), RuntimeEntityId(id + 10))
            .unwrap();
    }

    let effects = lifecycle.shutdown();
    assert_eq!(lifecycle.readiness(), WorldReadiness::ShuttingDown);
    assert_eq!(lifecycle.connections().count(), 0);
    assert_eq!(
        effects,
        vec![
            ClientLifecycleEffect::InvokeLogout {
                connection: ConnectionId(1),
                client: RuntimeEntityId(11),
                mob: None,
            },
            ClientLifecycleEffect::DeleteClient {
                client: RuntimeEntityId(11),
            },
            ClientLifecycleEffect::InvokeLogout {
                connection: ConnectionId(2),
                client: RuntimeEntityId(12),
                mob: None,
            },
            ClientLifecycleEffect::DeleteClient {
                client: RuntimeEntityId(12),
            },
        ]
    );
    assert_eq!(
        lifecycle.connect(ConnectionId(3), "late"),
        Err(ClientLifecycleError::WorldShuttingDown)
    );
}
