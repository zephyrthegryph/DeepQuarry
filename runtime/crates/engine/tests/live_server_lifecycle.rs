use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc},
};

use bevy_ecs::entity::Entity;
use rustydream_ecs::{DmOutputEvent, DmOutputTarget, DmUiEvent, DmValue, DmVerbInfo};
use rustydream_engine::{
    live_server::{ClientIdentityProvider, ClientRuntimeEntrypoints, LiveWorldCoordinator},
    world_thread::{WorldTaskId, WorldTaskState, WorldThreadRuntime},
};
use rustydream_ir::{Constant, Program, TypeDefinition};
use rustydream_protocol::initialization::{
    ClientPhaseOneForm5161687, ClientPhaseOnePayload5161687,
};
use rustydream_server::{
    client_lifecycle::{ClientLifecycle, ConnectionId, LoginState, WorldReadiness},
    runtime_listener::{RuntimeServerCommand, RuntimeServerEvent},
};

struct FixedIdentityProvider;

impl ClientIdentityProvider for FixedIdentityProvider {
    fn resolve_ckey(
        &self,
        _identity: &ClientPhaseOneForm5161687,
    ) -> Result<Option<String>, String> {
        Ok(Some("verified-user".into()))
    }
}

fn identity_fixture() -> ClientPhaseOneForm5161687 {
    ClientPhaseOneForm5161687::NonGuest(ClientPhaseOnePayload5161687 {
        opaque_prefix: [0; 23],
        world_scoped_word: 0,
        persistent_client_token: [0; 16],
        opaque_post_token: 0x47,
        identity_form: 0x16,
        opaque_trailer: [0; 5],
    })
}

fn percent_decode(value: &[u8]) -> String {
    let mut decoded = Vec::with_capacity(value.len());
    let mut index = 0;
    while index < value.len() {
        if value[index] == b'%' && index + 2 < value.len() {
            let hex = |byte: u8| match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => panic!("invalid percent escape"),
            };
            decoded.push((hex(value[index + 1]) << 4) | hex(value[index + 2]));
            index += 3;
        } else {
            decoded.push(value[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap()
}

#[derive(Default)]
struct Runtime {
    next_entity: u64,
    advances: usize,
    fields: Vec<(Entity, String, DmValue)>,
    deleted: Vec<Entity>,
    tasks: BTreeMap<WorldTaskId, WorldTaskState>,
    output_events: Vec<DmOutputEvent>,
    scheduled: Vec<(u32, Option<Entity>, Option<Entity>, Vec<DmValue>)>,
    ui_events: Vec<DmUiEvent>,
    resumed_prompts: Vec<(u32, DmValue)>,
    verbs: BTreeMap<Entity, Vec<DmVerbInfo>>,
    complete_scheduled_calls: bool,
}

impl WorldThreadRuntime for Runtime {
    fn allocate(&mut self, _type_id: u32) -> Result<Entity, String> {
        self.next_entity += 1;
        Ok(Entity::from_bits(self.next_entity))
    }

    fn store_field(&mut self, entity: Entity, name: &str, value: DmValue) -> Result<(), String> {
        self.fields.push((entity, name.into(), value));
        Ok(())
    }

    fn load_field(&self, entity: Entity, name: &str) -> Result<DmValue, String> {
        Ok(self
            .fields
            .iter()
            .rev()
            .find(|(owner, field, _)| *owner == entity && field == name)
            .map(|(_, _, value)| value.clone())
            .unwrap_or(DmValue::Null))
    }

    fn associate_client_mob(&mut self, client: Entity, mob: Entity) -> Result<(), String> {
        self.store_field(client, "mob", DmValue::Entity(mob))
    }

    fn delete(&mut self, entity: Entity) -> Result<(), String> {
        self.deleted.push(entity);
        Ok(())
    }

    fn schedule(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        if !self.complete_scheduled_calls {
            unreachable!("creation-only fixture has no procedures")
        }
        self.schedule_with_usr(procedure, source, None, arguments)
    }

    fn schedule_with_usr(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        usr: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        self.scheduled.push((procedure, source, usr, arguments));
        let task = WorldTaskId(900 + self.scheduled.len() as u64);
        if self.complete_scheduled_calls {
            self.tasks
                .insert(task, WorldTaskState::Complete(DmValue::Null));
        }
        Ok(task)
    }

    fn step_from(&self, _entity: Entity, _direction: i32) -> Result<DmValue, String> {
        Ok(DmValue::Entity(Entity::from_bits(3)))
    }

    fn advance(&mut self) {
        self.advances += 1;
    }

    fn take_task_state(&mut self, task: WorldTaskId) -> Option<WorldTaskState> {
        self.tasks.remove(&task)
    }

    fn drain_output_events(&mut self) -> Vec<DmOutputEvent> {
        std::mem::take(&mut self.output_events)
    }

    fn drain_ui_events(&mut self) -> Vec<DmUiEvent> {
        std::mem::take(&mut self.ui_events)
    }

    fn resume_prompt(&mut self, prompt_id: u32, value: DmValue) -> Result<(), String> {
        self.resumed_prompts.push((prompt_id, value));
        Ok(())
    }

    fn display_value(&self, value: &DmValue) -> String {
        match value {
            DmValue::String(value) => value.clone(),
            value => format!("{value:?}"),
        }
    }

    fn entity_verbs(&self, entity: Entity) -> Result<Vec<DmVerbInfo>, String> {
        Ok(self.verbs.get(&entity).cloned().unwrap_or_default())
    }
}

fn coordinator() -> LiveWorldCoordinator {
    LiveWorldCoordinator::new(ClientRuntimeEntrypoints {
        client_type: 7,
        initial_mob_type: None,
        initial_mob_initializer: None,
        initial_mob_new: None,
        client_initializer: None,
        client_new: None,
        client_move: None,
        client_topic: None,
        mob_login: None,
        mob_logout: None,
    })
    .unwrap()
}

#[test]
fn client_entrypoints_inherit_initializers_from_type_ancestors() {
    let program = Program {
        types: vec![
            TypeDefinition {
                id: Some(1),
                path: "/world".into(),
                variables: BTreeMap::from([("mob".into(), Constant::TypeId(4))]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(2),
                path: "/client/base".into(),
                init_procedure: Some(20),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(3),
                path: "/client".into(),
                parent_id: Some(2),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(4),
                path: "/mob/new_player".into(),
                parent_id: Some(5),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(5),
                path: "/mob".into(),
                init_procedure: Some(50),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let entrypoints = ClientRuntimeEntrypoints::resolve(&program).unwrap();
    assert_eq!(entrypoints.client_initializer, Some(20));
    assert_eq!(entrypoints.initial_mob_initializer, Some(50));
}

#[test]
fn authenticated_movement_invokes_client_move_with_mob_as_usr() {
    let connection = ConnectionId(19);
    let mut host = LiveWorldCoordinator::new(ClientRuntimeEntrypoints {
        client_type: 7,
        initial_mob_type: None,
        initial_mob_initializer: None,
        initial_mob_new: None,
        client_initializer: None,
        client_new: None,
        client_move: Some(88),
        client_topic: None,
        mob_login: None,
        mob_logout: None,
    })
    .unwrap();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    host.register_transport(connection, "127.0.0.1:10019".parse().unwrap())
        .unwrap();
    host.authenticate(&mut runtime, connection, "walker")
        .unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);
    host.lifecycle_mut()
        .associate_mob(
            connection,
            Some(rustydream_server::client_lifecycle::RuntimeEntityId(2)),
        )
        .unwrap();

    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::Movement {
            connection,
            direction: 4,
        },
    )
    .unwrap();

    assert_eq!(
        runtime.scheduled,
        vec![(
            88,
            Some(Entity::from_bits(1)),
            Some(Entity::from_bits(2)),
            vec![DmValue::Entity(Entity::from_bits(3)), DmValue::Number(4.0),],
        )]
    );
}

#[test]
fn registered_verbs_preserve_client_and_mob_source_with_mob_usr() {
    let connection = ConnectionId(21);
    let peer = "127.0.0.1:10021".parse().unwrap();
    let mut host = LiveWorldCoordinator::with_lifecycle_and_identity_provider(
        ClientRuntimeEntrypoints {
            client_type: 7,
            initial_mob_type: Some(8),
            initial_mob_initializer: None,
            initial_mob_new: None,
            client_initializer: None,
            client_new: None,
            client_move: None,
            client_topic: None,
            mob_login: Some(90),
            mob_logout: None,
        },
        ClientLifecycle::default(),
        Arc::new(FixedIdentityProvider),
    )
    .unwrap();
    let (outbound, mut receiver) = rustydream_server::runtime_listener::ClientOutbound::channel();
    let mut runtime = Runtime {
        complete_scheduled_calls: true,
        ..Default::default()
    };
    runtime.verbs.insert(
        Entity::from_bits(1),
        vec![DmVerbInfo {
            procedure: 101,
            name: "Client verb".into(),
            description: "client description".into(),
            category: "OOC.Client".into(),
            argument_count: 0,
            argument_types: Vec::new(),
            attributes: 1 << 6,
        }],
    );
    runtime.verbs.insert(
        Entity::from_bits(2),
        vec![DmVerbInfo {
            procedure: 102,
            name: "Mob verb".into(),
            description: "mob description".into(),
            category: "IC.Game".into(),
            argument_count: 0,
            argument_types: Vec::new(),
            attributes: 0,
        }],
    );
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveReady {
            connection,
            peer,
            identity: Some(identity_fixture()),
            outbound,
        },
    )
    .unwrap();
    let (_tx, rx) = mpsc::channel();
    let mut pump_errors = Vec::new();
    for _ in 0..32 {
        let progress = host.pump(&mut runtime, &rx);
        pump_errors.extend(progress.network_errors);
        pump_errors.extend(progress.runtime_errors);
        pump_errors.extend(
            progress
                .bridge
                .failures
                .into_iter()
                .map(|failure| failure.message),
        );
    }
    assert_eq!(
        host.lifecycle().session(connection).unwrap().state,
        LoginState::Ready
    );
    let session = host.lifecycle().session(connection).unwrap();
    assert_eq!(session.client.unwrap().0, Entity::from_bits(1).to_bits());
    assert_eq!(session.mob.unwrap().0, Entity::from_bits(2).to_bits());
    let published = std::iter::from_fn(|| receiver.try_recv().ok()).collect::<Vec<_>>();
    assert!(
        published
            .iter()
            .filter(|command| matches!(command, RuntimeServerCommand::RegisterVerb { .. }))
            .count()
            >= 2,
        "published commands: {published:?}; pump errors: {pump_errors:?}"
    );
    assert!(published.iter().any(|command| matches!(
        command,
        RuntimeServerCommand::RegisterVerb {
            name,
            attributes,
            ..
        } if name == "Client verb" && *attributes == 1 << 6
    )));
    let statbrowser_message = published
        .iter()
        .find_map(|command| match command {
            RuntimeServerCommand::TargetedOutput { text, control }
                if control == b"statbrowser:update" =>
            {
                Some(percent_decode(text))
            }
            _ => None,
        })
        .expect("ready clients receive a statbrowser verb initialization message");
    let statbrowser_message: serde_json::Value =
        serde_json::from_str(&statbrowser_message).unwrap();
    assert_eq!(statbrowser_message["type"], "init_verbs");
    assert_eq!(
        statbrowser_message["payload"]["panel_tabs"],
        serde_json::json!(["OOC.Client", "IC.Game"])
    );
    assert_eq!(
        statbrowser_message["payload"]["verblist"],
        serde_json::json!([
            ["OOC.Client", "Client verb", "client description"],
            ["IC.Game", "Mob verb", "mob description"]
        ])
    );
    let status_message = published
        .iter()
        .filter_map(|command| match command {
            RuntimeServerCommand::TargetedOutput { text, control }
                if control == b"statbrowser:update" =>
            {
                serde_json::from_str::<serde_json::Value>(&percent_decode(text)).ok()
            }
            _ => None,
        })
        .find(|message| message["type"] == "update_stat")
        .expect("ready clients receive an initial Status-tab update");
    assert_eq!(
        status_message["payload"]["ping_str"],
        "Connected to RustyDream"
    );
    assert!(status_message["payload"]["other_str"].is_array());

    for verb_index in 0..=1 {
        host.handle_network_event(
            &mut runtime,
            RuntimeServerEvent::InvokeVerb {
                connection,
                verb_index,
                arguments: Vec::new(),
            },
        )
        .unwrap();
    }

    assert!(runtime.scheduled.contains(&(
        101,
        Some(Entity::from_bits(1)),
        Some(Entity::from_bits(2)),
        Vec::new(),
    )));
    assert!(runtime.scheduled.contains(&(
        102,
        Some(Entity::from_bits(2)),
        Some(Entity::from_bits(2)),
        Vec::new(),
    )));

    runtime
        .store_field(
            Entity::from_bits(1),
            "mob",
            DmValue::Entity(Entity::from_bits(3)),
        )
        .unwrap();
    host.pump(&mut runtime, &rx);
    assert_eq!(
        host.lifecycle().session(connection).unwrap().mob,
        Some(rustydream_server::client_lifecycle::RuntimeEntityId(
            Entity::from_bits(3).to_bits()
        ))
    );
}

#[test]
fn authenticated_topic_invokes_client_topic_with_href_list_and_mob_usr() {
    let connection = ConnectionId(20);
    let mut host = LiveWorldCoordinator::new(ClientRuntimeEntrypoints {
        client_type: 7,
        initial_mob_type: None,
        initial_mob_initializer: None,
        initial_mob_new: None,
        client_initializer: None,
        client_new: None,
        client_move: None,
        client_topic: Some(89),
        mob_login: None,
        mob_logout: None,
    })
    .unwrap();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    host.register_transport(connection, "127.0.0.1:10020".parse().unwrap())
        .unwrap();
    host.authenticate(&mut runtime, connection, "browser-user")
        .unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);
    host.lifecycle_mut()
        .associate_mob(
            connection,
            Some(rustydream_server::client_lifecycle::RuntimeEntityId(2)),
        )
        .unwrap();

    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::Topic {
            connection,
            topic: b"?action=open+panel&id=7".to_vec(),
        },
    )
    .unwrap();

    let (procedure, source, usr, arguments) = &runtime.scheduled[0];
    assert_eq!(
        (*procedure, *source, *usr),
        (89, Some(Entity::from_bits(1)), Some(Entity::from_bits(2)))
    );
    assert_eq!(
        arguments[0],
        DmValue::String("action=open+panel&id=7".into())
    );
    let DmValue::AssociativeList(href_list) = &arguments[1] else {
        panic!("Topic href_list was not associative");
    };
    assert_eq!(
        href_list.get(&DmValue::String("action".into())),
        DmValue::String("open panel".into())
    );
    assert_eq!(arguments[2], DmValue::Null);
}

#[test]
fn readiness_gates_client_allocation_but_not_transport_registration() {
    let connection = ConnectionId(1);
    let peer = "127.0.0.1:10001".parse().unwrap();
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveReady {
            connection,
            peer,
            identity: None,
            outbound: rustydream_server::runtime_listener::ClientOutbound::channel().0,
        },
    )
    .unwrap();
    host.authenticate(&mut runtime, connection, "alice")
        .unwrap();

    assert_eq!(host.connections().len(), 1);
    assert!(runtime.fields.is_empty());
    assert_eq!(
        host.lifecycle().session(connection).unwrap().state,
        LoginState::WaitingForWorld
    );

    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);
    assert!(
        runtime.fields.iter().any(|(_, name, value)| {
            name == "ckey" && value == &DmValue::String("alice".into())
        })
    );
    assert_eq!(
        host.lifecycle().session(connection).unwrap().state,
        LoginState::Ready
    );
}

#[test]
fn dm_output_to_client_is_routed_only_to_its_authenticated_transport() {
    let connection = ConnectionId(2);
    let peer = "127.0.0.1:10002".parse().unwrap();
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    let (outbound, mut receiver) = rustydream_server::runtime_listener::ClientOutbound::channel();
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveReady {
            connection,
            peer,
            identity: None,
            outbound,
        },
    )
    .unwrap();
    host.authenticate(&mut runtime, connection, "alice")
        .unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);
    let client = host
        .lifecycle()
        .session(connection)
        .unwrap()
        .client
        .unwrap();
    runtime.output_events.push(DmOutputEvent {
        target: DmOutputTarget::Entity(Entity::from_bits(client.0)),
        value: DmValue::String("hello".into()),
    });
    let progress = host.pump(&mut runtime, &rx);
    assert!(progress.network_errors.is_empty());
    assert_eq!(
        receiver.try_recv().unwrap(),
        RuntimeServerCommand::TargetedOutput {
            text: b"hello".to_vec(),
            control: b"output".to_vec(),
        }
    );
    runtime.ui_events.push(DmUiEvent::Winset {
        recipient: DmValue::Entity(Entity::from_bits(client.0)),
        control: "lobby_browser".into(),
        parameters: "is-visible=true".into(),
    });
    let progress = host.pump(&mut runtime, &rx);
    assert!(progress.network_errors.is_empty());
    assert_eq!(
        receiver.try_recv().unwrap(),
        RuntimeServerCommand::Winset {
            control: b"lobby_browser".to_vec(),
            parameters: b"is-visible=true".to_vec(),
        }
    );
    runtime.ui_events.push(DmUiEvent::InterfaceQuery {
        recipient: DmValue::Entity(Entity::from_bits(client.0)),
        control: "lobby_browser".into(),
    });
    let progress = host.pump(&mut runtime, &rx);
    assert!(progress.network_errors.is_empty());
    assert_eq!(
        receiver.try_recv().unwrap(),
        RuntimeServerCommand::InterfaceQuery {
            control: b"lobby_browser".to_vec(),
        }
    );
}

#[test]
fn dm_prompt_routes_to_owner_and_reply_resumes_runtime() {
    let connection = ConnectionId(21);
    let peer = "127.0.0.1:10021".parse().unwrap();
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    let (outbound, mut receiver) = rustydream_server::runtime_listener::ClientOutbound::channel();
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveReady {
            connection,
            peer,
            identity: None,
            outbound,
        },
    )
    .unwrap();
    host.authenticate(&mut runtime, connection, "prompt-user")
        .unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);
    let client = host
        .lifecycle()
        .session(connection)
        .unwrap()
        .client
        .unwrap();
    runtime.ui_events.push(DmUiEvent::Prompt {
        prompt_id: 7,
        recipient: DmValue::Entity(Entity::from_bits(client.0)),
        type_mask: 0x3,
        title: "Title".into(),
        message: "Question".into(),
        default_value: DmValue::String("default".into()),
        choices: None,
    });

    let progress = host.pump(&mut runtime, &rx);
    assert!(progress.network_errors.is_empty());
    assert_eq!(
        receiver.try_recv().unwrap(),
        RuntimeServerCommand::Prompt {
            prompt_id: 7,
            title: b"Title".to_vec(),
            default_value: b"default".to_vec(),
            message: b"Question".to_vec(),
            input_flags: 0x84,
        }
    );
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::PromptReply {
            connection,
            prompt_id: 7,
            value: rustydream_protocol::typed_value::OwnedClientTypedValue::Text(
                b"answer".to_vec(),
            ),
        },
    )
    .unwrap();
    assert_eq!(
        runtime.resumed_prompts,
        vec![(7, DmValue::String("answer".into()))]
    );
}

#[test]
fn verified_identity_provider_authenticates_and_allocates_client() {
    let connection = ConnectionId(8);
    let peer = "127.0.0.1:10008".parse().unwrap();
    let mut host = LiveWorldCoordinator::with_lifecycle_and_identity_provider(
        ClientRuntimeEntrypoints {
            client_type: 7,
            initial_mob_type: None,
            initial_mob_initializer: None,
            initial_mob_new: None,
            client_initializer: None,
            client_new: None,
            client_move: None,
            client_topic: None,
            mob_login: None,
            mob_logout: None,
        },
        ClientLifecycle::default(),
        Arc::new(FixedIdentityProvider),
    )
    .unwrap();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);

    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveReady {
            connection,
            peer,
            identity: Some(identity_fixture()),
            outbound: rustydream_server::runtime_listener::ClientOutbound::channel().0,
        },
    )
    .unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);

    assert!(host.connections().next().unwrap().authenticated);
    assert!(runtime.fields.iter().any(|(entity, name, value)| {
        *entity == Entity::from_bits(1)
            && name == "ckey"
            && value == &DmValue::String("verified-user".into())
    }));
    assert!(
        runtime
            .fields
            .iter()
            .any(|(_, name, value)| { name == "byond_build" && value == &DmValue::Number(1687.0) })
    );
    assert_eq!(
        host.lifecycle().session(connection).unwrap().state,
        LoginState::Ready
    );
}

#[test]
fn disconnect_unregisters_transport_and_deletes_constructed_client() {
    let connection = ConnectionId(2);
    let peer = "127.0.0.1:10002".parse().unwrap();
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    host.register_transport(connection, peer).unwrap();
    host.authenticate(&mut runtime, connection, "bob").unwrap();
    let (_tx, rx) = mpsc::channel();
    host.pump(&mut runtime, &rx);
    host.pump(&mut runtime, &rx);

    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveDisconnected { connection, peer },
    )
    .unwrap();
    assert_eq!(host.connections().len(), 0);
    assert!(host.lifecycle().session(connection).is_none());
    assert_eq!(runtime.deleted.len(), 1);
}

#[test]
fn every_host_turn_pumps_the_world_runtime() {
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let (_tx, rx) = mpsc::channel();
    for _ in 0..4 {
        host.pump(&mut runtime, &rx);
    }
    assert_eq!(runtime.advances, 4);
}

#[test]
fn shutdown_drains_clients_and_rejects_late_authentication() {
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    for id in [1, 2] {
        host.register_transport(
            ConnectionId(id),
            format!("127.0.0.1:{}", 11000 + id).parse().unwrap(),
        )
        .unwrap();
        host.authenticate(&mut runtime, ConnectionId(id), format!("user{id}"))
            .unwrap();
    }
    let (_tx, rx) = mpsc::channel();
    for _ in 0..3 {
        host.pump(&mut runtime, &rx);
    }

    host.begin_shutdown(&mut runtime);
    while !host.is_idle() {
        host.pump(&mut runtime, &rx);
    }
    assert_eq!(host.lifecycle().readiness(), WorldReadiness::ShuttingDown);
    assert_eq!(host.connections().len(), 0);
    assert_eq!(runtime.deleted.len(), 2);
    assert!(host.is_idle());
    assert!(
        host.register_transport(ConnectionId(3), "127.0.0.1:12003".parse().unwrap())
            .is_err()
    );
}

#[test]
fn disconnect_during_client_construction_does_not_leak_the_entity() {
    let connection = ConnectionId(4);
    let peer = "127.0.0.1:10004".parse().unwrap();
    let mut host = coordinator();
    let mut runtime = Runtime::default();
    let effects = host.lifecycle_mut().world_ready().unwrap();
    host.publish_boot_ready(&mut runtime, effects);
    host.register_transport(connection, peer).unwrap();
    host.authenticate(&mut runtime, connection, "short-lived")
        .unwrap();

    // The /client entity exists but its constructor work has not run.
    assert_eq!(runtime.fields.len(), 6);
    host.handle_network_event(
        &mut runtime,
        RuntimeServerEvent::InteractiveDisconnected { connection, peer },
    )
    .unwrap();
    let (_tx, rx) = mpsc::channel();
    while !host.is_idle() {
        host.pump(&mut runtime, &rx);
    }
    assert_eq!(runtime.deleted.len(), 1);
}
